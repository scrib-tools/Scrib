# Interaction: using objects (grips, uses, hand poses as hot-reloaded data)

Status: design 2026-12-03; OU0-OU3 built 2026-12-03 ("As built"). Part of [interaction.md](interaction.md); extends
[interaction-carry.md](interaction-carry.md) (`HeldProp`, `CarryDef.grips`) and rides on
[interaction-data.md](interaction-data.md) (record kinds, mod layers, dev reload). Replaces the motion-generation
plan for a prop table in the generator repo (MG7b, `motiongen/props.toml`, never written). Lane roadmap:
[interaction](../../../docs/roadmaps/interaction.md) Stage 4, rows OU0-OU6.

## Goal (owner 2026-12-03)

> "The interaction pass with objects should indeed allow to have animations. Like, a NPC grab a cup, it's not to
> carry it around but to drink from it. The cup shouldn't be held like a hammer but with the opening on top. Same for
> chair: they can carry them, but to slide it backward and sit on it."
>
> "We shouldn't hardcode things. The 'animation pass' that will add info about where objects should be held etc
> (the table) should be a simple file that can be hot reloaded, like animations etc."

1. **An object is held for a use, not just carried.** One object has several uses, each with its own grip: a cup is
   carried upright and drunk from (opening to the mouth); a chair is dragged, or pulled back by its backrest and then
   sat on; a broom is carried or swept with; a book is carried or read. The grip (which hand, where on the object, how
   the fingers close, which way the object faces) belongs to the use.
2. **The table is data, one simple file, hot-reloaded.** Every grip, keypoint, hand pose and use is a record in a
   text file of the content pack, patchable by any mod, re-read while the game runs (dev builds) and by the generator
   on every run. Saving the file changes the hands in the running game within a second, as `anim_hot` does for clips
   (MQ21). No grip, offset, angle or finger value lives in Rust or Python code; code holds the schema and the maths.
3. **One table for the generator and the game.** The offline clip generator (scrib-motiongen) places the prop and
   the hands from the same records the runtime attaches and IKs with, so a generated drink clip and the live drink
   agree by construction.
4. **Modern references only** (owner 2026-12-03: Skyrim "is a very old game and there are probably better ways"):
   UE5, Unity Final IK, current research datasets. Old Bethesda systems are not a model.

## Reuse check (CONTRIBUTING rule 0)

| Step | Finding | Verdict |
|---|---|---|
| Bevy 0.20 | `file_watcher` hot-reloads one typed asset per handle (`examples/asset/hot_asset_reloading.rs`); no notion of mods patching one record, no grip, prop or hand-IK system (Bevy's `AnimationGraph` has no IK; wiki [animation](../../../docs/wiki/engine/animation.md) "Bevy features used") | reload: ours already covers it (next row); grips: build |
| Our pipeline | `sf_records` record files (RON, TOML) with define/patch/delete and mod layers; dev reload already wired: `sf_vfs` watcher (`mw_boot_bevy/src/hot_reload.rs`) → `LiveRecords` replaced → `sf.interact.*` rebuilt ([interaction-data.md](interaction-data.md) "Reload, saves, net") | **reuse**: three new record kinds on the same path, no new loader or watcher |
| Our IK | graph ops `HandIk` (target slot + weight param; compiles to a `LimbIk`), `FullBodyIk` (`sf_anim_graph/src/asset.rs`), solver `two_bone_ik` (`sf_anim/src/ik.rs:138`); host grip feed `mw_player_bevy/src/grip.rs` (ledge, wall brace) writes the `hand_l`/`hand_r` targets and `hand_ik_l`/`hand_ik_r` weights (`mw_graphs` `build.rs`) of the player, dummy and NPC fighters only (corrected 2026-12-03 OU0: the ops are `sf_anim_graph`'s, not `sf_anim`'s) | **reuse**; held props become a fourth grip source. **Corrected 2026-12-07:** no feed reached a walker until "Reach and place" (`held_host::walker_hands`), so NPC uses ran with no hand IK at all, and the humanoid graph had no `FullBodyIk` node |
| Our attach | rigid props on a socket joint (`held.rs`, wiki [characters](../../../docs/wiki/engine/characters.md) "Held items"; MG7a one-prop hand attach in preview) | **reuse**, offset now read from the use's grip |
| Our defs | `CarryDef { grips: SmallVec<[Grip; 2]>, .. }`, `Grip { local: Frame }` (`sf_interaction/src/def.rs:260-275`): a frame, no use, hand side, finger pose or orientation rule | **extend**: `CarryDef.grips` becomes the `carry` use of this spec |
| Crates | `bevy_mod_inverse_kinematics` 0.13 lists Bevy 0.20 in its README (MIT/Apache; positional + pole targets, no multi-effector or fingers); `bevy_fabrik` (Bevy 0.15), `bevy_ik` (Bevy 0.9, WIP) stale | not needed: our IK already runs in the graph |
| Data to copy | GRAB, GOAL: Max Planck non-commercial licence (github.com/otaheri/GRAB, /GOAL); OakInk/OakInk2, AffordPose dataset licences not stated | **copy no data**; mirror their *shape* (next sections) and author our own rows |
| Generators | CHOIS, OMOMO, HOI-Diff: MIT code, SMPL-X bodies, no per-task grasp table, fingers not stated; HOIDiNi (arxiv 2506.15625): text + object mesh → body, fingers, object and per-frame contacts, code licence and weights unconfirmed | candidates for the MQ "candidate generators" list (motion-quality.md); not a dependency of this spec |

## Industry comparison

Sources read 2026-12-03; first-party talks on TLOU2, RDR2, Hitman, Horizon or Spider-Man prop grips were not
found (searched; titles only), so they are not claimed here.

| Topic | Industry | Ours | Verdict |
|---|---|---|---|
| Where contact data lives | Unity Final IK: `InteractionObject` + `InteractionTarget` children **on the prop**, one target per effector, a posed hand copied onto the character [FIK]; UE community weapon practice: a grip socket on the prop mesh + per-prop offset, converted to hand space as the IK effector [UEF1]; UE Smart Objects: slot transforms on a data-asset definition, no hand data [SO] | grips on the object class, per use, in records | **match** for where the data lives (Final IK model), data not components. **Corrected 2026-12-07:** until "Reach and place" the runtime used a grip only after `attach` (the prop jumped onto the clip's hand) and never as the reaching hand's target, so the data matched and the behaviour did not |
| Where timing lives | UE Motion Warping: the montage names a warp target, the system supplies its transform at runtime [MW]; Final IK: weight curves and events (pick-up, pause) on the object [FIK] | clips carry timing as events (attach, contact, release, tilt window) and name the keypoint they align to; the object supplies the transform | **match** (UE split: clip = when, object = where). **Corrected 2026-12-07:** "the object supplies the transform" was not built: nothing moved the hand to the object's transform before "Reach and place" |
| Several uses per object | Smart Objects: several slots, per-slot behaviour definition, tag filters [SO]; Contextual Animation: several Sets per scene asset, picked by criteria (driver vs passenger car entry) [CAS] | uses keyed by name on the class (`carry`, `drink`, `pull_out`), each with its own grip and clip family, picked by the verb | **match** |
| Approach from any side | Final IK target `pivot`: the hand target twists/swings about it so one target serves any approach angle [FIK-T] | `pivot` + `twist` allowance per grip | **match** |
| Finger pose | Final IK `HandPoser` copies a posed hand [FIK]; UE forum: one single-frame pose animation per grip class [UEF2] | named hand poses (`sf.anim.hand_pose`), one-frame poses per skeleton, weighted in by the grip | **match** |
| Functional orientation (opening up) | kPAM: task goals as constraints on named semantic keypoints, category-level (mugs) (arxiv 1903.06684); AffordPose: palm translation + quaternion relative to the object per part affordance (github.com/GentlesJan/AffordPose); OakInk2: affordance → primitive task → hand mode (left/right/both) + text (arxiv 2403.19417) | named keypoints on the class (`opening`, `base`, `handle`, ...) + per-use `keep` rules (`opening` up within N deg) and grips in the object frame | **match** (kPAM keypoints, AffordPose grip frame, OakInk2 hand mode) |
| Data reload | not sourced for UE/Unity editors | dev hot reload of the records in the running game | ours |

## Model

Four record kinds (`sf.interact.prop_class`, `sf.interact.use`, `sf.anim.hand_pose`, `sf.anim.hand_frame`), registered
by `sf_interaction::data::register_kinds` beside `sf.interact.def` (so every adapter that registers IN48's kinds has
them). Names, never hashes; every number a field. Units: m, degrees in files (radians in memory).

**`sf.interact.prop_class`**: a kind of object, independent of any game's model ids.
- `keypoints`: named points (and optional axes) in the class frame. A value is a point, or an **expression over the
  model's cooked bounds** (`"top"`, `"bottom+0.02"`, `"centre"`, `"max_x"`), as `furniture.toml` already does for
  furniture sizes (MQ22), so one `cup` class fits every cup model of a pack without per-model numbers. Common names:
  `opening`, `base`, `handle`, `head`, `tip`, `seat`, `back_top`, `spine` (book). `up` is an axis (default +Y, the
  framework's up; corrected 2026-12-03 OU0, was +Z).
- `mass_class`, `material` come from the def as today; the class only names geometry.

**`sf.interact.use`**: one use of one class, record id `<class>.<use>` (`cup.drink`, `chair.pull_out`).
- `hands`: `right | left | either | both`; `dominant` for `either` (the holder's handedness, adapter).
- `grips`: per hand a **grip**: `at` (a keypoint name or a point), `palm` frame relative to it (translation +
  rotation in the hand frame convention below), `pose` (a hand pose name) + `curl` (0-1 weight toward it), `pivot`
  and `twist` (degrees the grip may swing about the pivot to face the holder, Final IK style).
- `keep`: orientation rules held by IK while the use runs, e.g. `{ axis = "up", toward = "world_up", within = 15 }`
  (cup carried upright), or `{ keypoint = "opening", toward = "bone:mouth", during = "tilt" }` (drink).
- `clips`: the clip family (`use.drink.cup`); clips carry events only: `attach`, `contact.<hand>`, `release`, and
  named windows (`tilt`, `sweep`) the `keep` rules refer to. A clip never stores a grip offset.
- `prop_motion`: `follow_hand` (default) or a prop track: `slide { axis, distance }` for `chair.pull_out` (the
  carry spec's `pre_move: Slide` moves here, interaction-carry.md "Chair pull-out"), `hinge`, `none` (stays put, hands
  only: wiping a table).
- `then`: an optional next use or slot (`chair.pull_out` → the chair's `sit` slot), so a chain is data.
- `on_leave`: an optional use run when the user leaves the `then` slot (`chair.pull_out` → `chair.push_in`, the
  push back; IN9b).
- `step_with` (0-1): the share of a track's move the user's feet go along with; `track_rate`: the clip's playback rate while
  the piece moves. Both let a clip authored for a 0.4 m pull cover the chair's 0.8 m.
- `approach`: an optional stand spot `(at: (x, y, z), yaw: deg)` in the seat frame the user starts the use from
  (`chair.pull_out` / `chair.push_in`: 0.85 m behind the seat, facing +Z; IN9b2, interaction-carry.md "As built (IN9b2)").
- `on_interrupt`: `drop | stow | keep` (default `drop`: a stagger, knockdown or Delirium takeover lets go of the
  prop as a physics body with the hand's velocity; `keep` for things strapped on). Covers what ai.md "Held prop
  under pre-emption" says for AI pre-emption, now for any interruption.
- `users`: the def's `TagFilter` (body type, size class), so a creature or child gets its own row.
- `carry_class`: a `sf.interact.carry_class` record (`speed_mul`, `can_sprint`, `can_roll`) that gates the holder
  while it holds for this use (IN35, interaction-carry.md "As built (IN35)"); `layer`: `upper` (default, over
  locomotion) or `full` (the pull-out's feet step), the montage slot its clip plays in.

**`sf.anim.hand_pose`**: a named finger pose per skeleton family: a one-frame pose (a clip reference, or joint
rotations in the skeleton's hand joints), `wrap_cyl`, `pinch`, `hook_handle`, `pole_two_hand`, `flat_palm`. The
pack ships the library for its skeletons. Until generated fingers arrive (MQ17, UniMate), this is the only finger
source; afterwards generated fingers win inside clips and the poses serve runtime-only holds.

**Hand frame convention** (framework, fixed): origin at the palm centre, +Y toward the middle fingertip, +Z out of
the palm, +X toward the thumb for the right hand (mirrored for the left). Each skeleton's adapter data gives the hand
bone → palm frame offset per side (one record per skeleton, `sf.anim.hand_frame`), so a grip row is skeleton-free.

**Bindings**: which models or base records are which class goes through IN48's bindings (base id, model path, tag),
so a pack or mod maps its tankards, cups and goblets to `cup` without touching grips.

Example (a record file of the pack's base mod; RON, or TOML through `sf_records`' `[[define]]` form, same fields;
OU0 fixed the names):

```ron
[
  define(kind: "sf.interact.prop_class", id: "cup", value: (keypoints: { "opening": "top", "base": "bottom", "body": "centre" })),
  define(kind: "sf.interact.use", id: "cup.carry", value: (
    hands: either,
    grips: { "main": (at: "body", palm: (t: (0.0, 0.0, -0.04), r: (0.0, 90.0, 0.0)), pose: "wrap_cyl", curl: 0.9, pivot: "body", twist: 180.0) },
    keep: [(axis: "up", toward: "world_up", within: 15.0)],
    clips: "use.carry.cup",
  )),
  define(kind: "sf.interact.use", id: "cup.drink", value: (
    grips: { "main": (at: "body", palm: (t: (0.0, 0.0, -0.04), r: (0.0, 90.0, 0.0)), pose: "wrap_cyl", curl: 1.0) },
    keep: [(keypoint: "opening", toward: "bone:mouth", during: "tilt")],
    clips: "use.drink.cup",
  )),
  define(kind: "sf.interact.use", id: "chair.pull_out", value: (
    hands: both,
    grips: {
      "left":  (at: "back_top", palm: (t: (-0.18, 0.0, 0.0), r: (0.0, 0.0, -90.0)), pose: "hook_handle", curl: 0.8),
      "right": (at: "back_top", palm: (t: (0.18, 0.0, 0.0),  r: (0.0, 0.0, 90.0)),  pose: "hook_handle", curl: 0.8),
    },
    prop_motion: slide(axis: "-z", distance: 0.4),
    then: "slot:sit",
    clips: "use.pull_out.chair",
  )),
]
```

## Runtime

- **Start a use** (player verb or AI `UseObject`, IN9/AI31): resolve `<class>.<use>`; a reach or a put-down first
  stands the body where it reaches ("Reach and place", "Stand pose"); every hand's IK rises to its grip by its grasp
  moment; the clip's `attach` event takes the prop from where it is against the grip hand and moves it onto
  `prop = hand_socket * palm_offset(skeleton) * grip.palm⁻¹` over `interact.use.grip_blend_s` (one kinematic
  transform per tick, the carry spec's cost; corrected 2026-12-07: it was parented at once, a jump); the second
  hand's grip is a `HandIk` target through the grip feed; the hand pose closes with the reach weight.
- **`keep` rules** run as small IK corrections after the clip (wrist twist first, then forearm): an upright cup
  stays upright through a walk cycle whose generated hand tilts it. A rule that cannot be met within its limit logs
  once and holds the nearest pose (never a pop).
- **Prop tracks** (`slide`): the prop moves kinematically along its axis between `contact` and `release`, synced
  to the clip's phase; the hands follow the prop (IK), not the reverse.
- **End**: `release` re-parents to the world: with a destination (`StartUse::place`) exactly on it at rest
  (`UseOutcome::Placed`, "Reach and place"), else at rest where the hand left it, or a dynamic body if dropped; `then`
  starts the next use or claims the slot.
- **Dev hot reload**: on `LiveRecords` replaced, `ObjectUseData` is rebuilt (interaction-data.md path); every
  running use re-reads its grip and `keep` rules on the next tick, so editing a palm offset moves the hand on screen
  without restarting the use; a removed use ends its runs with `on_interrupt`. Release builds resolve once at load.
- **Tier 0 / LOD**: off-screen and LOD tiers skip IK and `keep`; the prop rides the socket with the grip offset only
  (crowd-lod.md C1 already reparents held props to the root).

## Reach and place (owner go 2026-12-07)

The hand goes to the object and the object ends where it was meant to go, for any body on any surface. Before this
section the runtime trusted the clip: the prop rested until `attach`, then jumped onto wherever the clip's hand was
(~18 cm for the cup), and a put-down let go into physics from the air (0.94 m above a 0.80 m table: the cup fell,
BG-215/218). Walkers had no hand IK feed at all.

**Design.**
- **Every hand reaches its grip** (`sf_interaction::use_run::grasp_time`, `reach_weight`): its IK target is
  `hand_on_grip(prop, grip)` on the resting (or tracked) prop, its weight a smoothstep rising over
  `interact.use.reach_s` to 1 at the hand's grasp moment: `attach`, a track's first contact (every hand is on the
  prop before it moves), or the hand's own `contact.<hand>` mark when that comes first. Finger poses close with the
  same weight. The target is flagged `fixed` (in the world): the host converts it with the frame it draws now.
- **Attach takes the prop from where it is**: at `attach` the prop's pose against the hand bone is kept and moves onto
  the grip's offset over `interact.use.grip_blend_s` (Meta ISDK's snap of the object to the pose over a snap
  duration [ISDK]). With the hand on its grip both are the same; a hand that falls short never makes the prop jump.
  The carrying hand then eases off the grip over `reach_s` (IK weight 1 → 0, the prop riding it).
- **Put-down = the same reach to a destination**: `StartUse::place` (use space, the prop's pose at rest). From
  `release − reach_s` the carrying hand's target is `place × offset⁻¹` (the hand that holds the prop there), weight 1
  at `release`; the use ends `UseOutcome::Placed` with `prop_world = place`, and the host sets the body exactly
  there, zero velocity ([META3]: only teleport to known valid positions). A carried use that releases with no
  destination lets go where the hand leaves it and warns `NoPlace`.
- **Which destination (decided 2026-12-07):** the asker's spot (`LetGo { at }`, the errand's `pick_spot` slot: the
  body upright, its bottom on the spot, at the yaw it is carried with so the wrist need not turn), else where the
  holder took the prop from (`TakenFrom`, the body's pose at the grab: a known valid pose), else (a prop received
  through a hand-over, no `TakenFrom`) upright on the first surface below it. **One path:** a `LetGo { at }` runs the
  class's `put_down` use (`PUT_DOWN_USE`) when the body's graph has its clip; without one the body is set on the same
  destination at once. Both end in `npc_hold::place_released` setting the exact pose. **One pick-up path** (review
  2026-12-07): a plain `HoldProp` of a resting prop (an errand's `Pick`) runs the class's `pick_up` use
  (`PICK_UP_USE`) with its stand pose and reach when the body's graph has its clip, else the carry takes it at once;
  a prop received through a hand-over is never picked up.
- **The trunk gives** (`mw_graphs` humanoid graph): a `FullBodyIk` op (`sf_anim::ik::FullBody`, PBIK shape) onto the
  same `hand_l`/`hand_r` targets runs before the arms' two-bone `HandIk`, its effector weights `hand_body_*`; the
  placed feet are pinned. The host raises `hand_body_*` from 0 at `interact.use.body_reach_share` of the arm's length
  to 1 at the arm's length, measured from the **rest pose's** shoulder (a trunk the solver bent never lowers its own
  gate). `max_lod` 0: off at anim LOD A1 and below, as the hands. **Order** (`mw_graphs` `build.rs`): the head's
  `LookAt` (chain chest, upperChest, neck, head) runs before `FullBodyIk`, so a trunk that bends after the head was
  aimed carries the head off its look target by its bend (BG-248; by construction, not measured).
- **Two-hand uses** (`chair.pull_out` `slide`): every hand's weight is 1 from the track's first contact, its target
  on the moving prop each frame, so both hands are on the backrest while it moves.
- **Stand pose (IK only finishes a reach; coordinator/owner 2026-12-07).** Before a use that reaches for a resting
  prop (the pick-up) or sets one down (the put-down's destination), the body is brought to a stand pose computed
  from the target and **this body's own reach**: `use_run::stand_for` puts the carrying shoulder
  `interact.use.stand_share` (0.8) of the arm's length from the target, horizontally as near as the height
  difference leaves, the body facing along the approach. The target is the **grip the use will take** with its
  **carrying hand** (the one-hand use's hand, else the holder's dominant one; the grip's point on the prop, a bucket's
  bail, not the prop's centre; for a put-down, where that grip ends with the prop on its destination), and the arm is
  that hand's: the graph's hand IK arm in the skeleton's **rest pose**, scaled by the body (`held_host::reach_of`,
  cached per animation asset, `RestArms`). Gameplay never reads the drawn pose (review pass B, 2026-12-07): the stand
  pose and the refusal are the same at any animation frame or anim LOD and whether the body is drawn. A body with no
  skeleton (a walker with no animator, or a graph without that hand's IK) has no arm and is refused like a grip out of
  reach: it could run no hand use anyway (its host samples no bones), and the refusal's fallbacks still finish a
  put-down. The way there is a straight move (`lead_in`'s align at
  `interact.use.align_mps` / `align_turn_dps`, as the chair's `approach`), swept with the body's capsule above its
  step against the static world, terrain and props; it stops where the sweep hits. The use starts once the body is
  within `interact.use.stand_within_m` (0.05 m) and `interact.use.stand_turn_deg` (10°) of the pose. One align per use
  (review fix 2026-12-07): once aligned the use starts from where the body stands, since a stand pose recomputed
  from the new feet turns with the approach and, for a target almost under the shoulder, circled it forever. A use asked
  while another runs (a put-down while carrying) is checked before the running one stops: the carry keeps the prop in
  the hand through the align and the link stops it only where the body reaches (review pass B: the cup used to hang in
  the air for the walk and turn, then ride back onto the hand). **Refusal:**
  at the nearest free stand pose the target lies farther from the shoulder than `stand_share` of the arm plus
  `interact.use.trunk_reach_m` (0.45 m at body scale 1, scaled with the body), or the move is longer than
  `interact.use.stand_max_m` (1 m: farther, the mover walks). How `trunk_reach_m` was measured
  (`mw_graphs` `hand_reach::full_body_reach_limit`, ignored test): grips 0.45 m ahead of the right shoulder at falling
  heights, trunk weight 1, feet pinned; the largest distance from the shoulder **past the full arm** (0.50 m) with the
  hand under 2 cm off was 0.48 m. The check adds it to `stand_share` (0.8) of the arm, not the full arm, so the
  refusal sits ~0.1 m inside what the solver reached (conservative; the elbow stays bent). The use does not start and `npc_hold::ReachRefused`
  says why, with the numbers and what was done instead (removed with the link or by the next ask). **Function
  before fidelity** (review 2026-12-07; no crouch yet): a refused put-down sets the prop on its destination with no
  reach (as with no clip: never carried on, never let go from the air); a refused plain hold's pick-up takes it by
  the carry's attach (as before the reach), unless the grip lies farther than `ai.errand.reach_m` plus the body's
  reach, where (as for a pick-up asked through `UseHeld`) the prop rests where it was taken from and `HoldRefused`
  ends the errand. Nothing waits on a refusal. The arm never straightens toward a target it cannot touch. Sources: approach to
  a standoff point with a warp window ending at the grasp, alignment kept through the action [MW][IW] (research note
  02 "A minimal robust recipe" (i) 2); "approach to a target position facing the object", then IK [AIH]; the clip is
  only "corrected slightly" by IK [PP]. **Errands walk to the stand pose** (`npc_hold::stand_feet`, the pose
  `stand_for` gives from the walker's feet for the use the link will run there (the class's pick-up or put-down when
  the body has its clip, else its carry), aimed with that use's carrying hand at its grip, the target the link's check
  uses (`npc_hold::use_target`), swept clear by the link's own capsule sweep from at most `stand_max_m` back along the
  approach, when it is in the body's reach): the navmesh point nearest it, the walk stopping `ai.errand.reach_m` short,
  the align covering the rest onto the same pose (review 2026-12-07: the approach had aimed the right arm at the
  prop's centre with no sweep, so for a low top it walked to a pose inside the table, 0.40 m from the link's); while the link picks the prop up the
  errand waits for the carry. Not built: a stand pose off the navmesh is caught only by the capsule sweep; crouching
  or a bend-down clip for floor-level props (a target below the reach refuses and falls back, above).

**Reuse check.** Bevy 0.20: no IK, no grasp (row "Bevy 0.20" above). Ours: the graph's `HandIk` and `FullBodyIk`
ops and `FullBody` solver already existed (reuse; the humanoid graph lacked the node); the player's grip feed
(`mw_player_bevy/src/grip.rs`) is the pattern the walker feed copies; `npc_hold::place_released` already set a body
upright on a spot (reused as the one place step). Crates: none needed (row "Crates").

**Industry comparison** (sources: the research note of 2026-12-07; URLs in "Sources").

| Topic | Industry | Ours | Verdict |
|---|---|---|---|
| The reach is corrected, never trusted | A reach clip picked from a coverage set is "corrected slightly" by a procedural IK solve on the picking hand, weight rising toward the pick-up time and easing out after [PP]; IK weight blended during the animation [AIH] | every hand's IK on its grip, weight → 1 by the grasp, eased out after | **match** (one clip per use; no coverage set yet: BG-190) |
| Attach only when the hand is on it | "At the point the IK weight is 100%, we know the hand is positioned on the object", then re-parent [AIH]; Final IK's `pickUp` event parents the object, pause/resume around the grasp [FIK] | attach at the clip's mark with the weight at 1 there; the prop taken from where it is and snapped onto the grip over a blend | **partial** (review 2026-12-07): weight 1 is set by the clock, not a measured arrival; nothing checks the hand's distance to the grip before attaching, so a hand the IK cannot bring there (out of reach, a clip far off) still attaches and the prop then slides onto it over `grip_blend_s`. Measured on the real graph instead (`held_real_tests` matrix: hand on its grip at attach, no slide after) |
| Snap of a free object to the pose | Meta ISDK "Snap Object to Pose" with a snap move duration [ISDK] | in-hand offset from the attach pose to the grip over `grip_blend_s` | **match** |
| Held object kinematic | hierarchy attachment requires kinematic [META2] | `HeldAttach` kinematic on the hand pose (IN35) | **match** |
| Put-down to a valid pose | "the best way to keep the physics system in a valid state is to only teleport objects to known valid positions" [META3]; reverse-of-pick-up not documented as such (research note "Not found") | the hand carries the prop to a destination (spot or where it was taken from), set exactly there at release | **match** with [META3]; the reach-to-surface is our inference from the pick-up rule |
| Trunk on a long reach | UE Full Body IK: per-effector strength, Pin to Input root for low-distance reaches where the torso stays [FBIK] | `FullBodyIk` weighted only past `body_reach_share` of the arm; two-bone arm alone below it | **match** (gated instead of a strength alpha) |
| Two-handed pin | second hand IK to a socket on the prop [PP][META2] | every grip hand pinned to its grip on the prop | **match** |
| Stand before the reach | approach to a standoff point facing the object, then IK finishes the reach [AIH]; a warp window aligns the root to the interaction's start pose [MW]; keep alignment through the action [IW] | the body aligns onto a stand pose computed from its own scaled arm (straight move, capsule-swept) before the use; out of reach refuses with numbers | **match** for the approach; **gap**: no warp window during the clip (the align ends before it starts); no crouch (floor-level targets fall back to no reach) |

**Tests.** `sf_interaction` `grasp_times_and_reach_weights_follow_the_marks`; `sf_interaction_bevy`
`tests_object_use.rs` (pick-up reaches and takes the cup with no move, also 5 cm short; put-down `Placed` exactly on
its destination, `NoPlace` without one; both chair hands pinned at weight 1 while it moves; `reach_s` read live);
`mw_graphs` `tests/it/hand_reach.rs` (a far grip bends the trunk and lands; cost measurement); `mw_walkers_bevy`
`held_real_tests::any_body_reaches_and_places_a_cup_on_any_table_top` (tops 0.60/0.80/1.00 m × scales 0.9/1.0/1.25
on this build's graph and the baked clips: hand on the grip at attach, elbow under 170 deg, cup move and put-down
error under 2 cm, or a refusal with numbers that leaves the cup where it rested), `the_stand_pose_limits_and_the_trunk_share_are_the_tunables` (`stand_max_m`, `body_reach_share` wired);
`the_stand_pose_is_the_same_whether_the_body_is_drawn_bent_or_not_at_all` (drawn mid-clip, drawn standing, never
drawn: one decision to the bit), `a_put_down_keeps_the_cup_in_the_hand_while_the_walker_aligns` (an align of 0.5 m or
more, the cup within 2 cm of the hand's grip every tick), `a_left_handed_pick_up_stands_for_the_left_arm_and_reaches_with_it`;
`npc_hold_tests::the_stand_target_is_the_grip_of_the_carrying_hand` (a bucket's bail, a left-handed use);
`sf_interaction` `a_stand_pose_puts_the_shoulder_its_share_of_the_arm_from_the_grip`; `mw_exterior_bevy`
`object_use_lab::tests::the_lab_npc_finds_where_to_stand_for_the_cup_from_every_round`; `mw_walkers_bevy` `errand_reach_tests` (errands on
drawn walkers: table to table through both uses within 2 cm of the slot; a floor spot and a floor cup fall back and
the errand ends; a given cup put down later is set on the floor; no `UseAlign`/`ReachRefused` left). Those real tests need the clip library
(`BEVYRROWIND_ANIM_SOURCES` in a worktree without `animation packs`; they skip otherwise).

### The clip leads (tankard, owner OK 2026-12-07)

For a use that carries its prop (`follow_hand`), the clip does the reach and the game corrects only what is left
(`held_host.rs` `ClipHand`, `npc_hold.rs` `ClipReach`):

- **Where to stand:** the feet and facing that put the clip's hand, at its grasp (`attach`, a put-down's `release`), on the
  real grip. "Stand pose" above is the fallback: no clip, nowhere free to stand, or a prop too far above or below the clip's reach.
- **The hand:** its target is the clip's hand now, moved by the gap between the clip's hand at its grasp and the real grip.
- **After `release`** the clip plays to its end, the walker standing (follow-through); a hand whose target ends leaves it on
  a spring.
- **Only the hand the clip moves:** clips are right-handed unless marked `contact.left`. A left-handed use of a right-handed
  clip falls back to "Stand pose" and the arm's IK. Its body still plays the right arm's motion: a left-handed holder needs a mirrored slot
  (the cook has `ClipRules::mirror`; no use picks a slot by hand yet).
- **Between two uses** (one frame without a run) the prop stays in the hand, not at its last place in the world: an aligning walker
  left its cup 2.8 cm behind for that frame (fixed 2026-12-07).

## Generator side (scrib-motiongen)

- Scrib exports the **resolved** table (code defaults + every mod layer) with the game CLI's `data export object-use <file>`
  (TOML, same schema); motiongen reads that file on every run (a path in its recipe or env, never a copy in
  its repo). Mods' grip changes thus reach generation too.
- A use recipe names `<class>.<use>`; MQ22's pose fit takes the grips as hand contact targets (as it takes furniture
  contacts today) and the clip-preview tool attaches the prop and poses the fingers from the same records (MG7b's
  preview part).
- Furniture `spots` in `motiongen/recipes/furniture.toml` duplicate the game's slot defs (entrances, slot frames);
  merging them into the same export is the motion-quality lane's call (logged as a follow-up, not part of OU).

## Movables and hand-overs as data (owner 2026-12-03)

> "It would be much easier to have a ledger of data for all these objects than having to recompile everything each
> time."

**Movables (OU6).** Today grips, uses and carry classes are records, but how heavy an object is and how it moves are
code: every body's mass is collision volume x a fixed density (`sf_physics/src/body.rs:252`, 1000 kg/m3), the
Strength-to-limits curves are literals (`mw_physics/src/lib.rs:47-55`), and a third-person drag has no data. OU6
moves all of it into the same record files, hot-reloaded:
- `sf.interact.prop_class` gains `mass_kg` (or `density` by `material`, from a `sf.physics.material` table) and
  `move`: `carry | drag | slide | fixed` (a chair or a table slides on the floor, a wardrobe is `fixed`), overriding the
  mass-threshold default. **`mass_kg` built with IN6b (2026-12-03)**: a loose furniture piece's mass (interaction-carry.md
  "As built (IN6b)"); items keep their item records' mass; `density`/`material` and `move` are still OU6's.
- `sf.interact.drag_class` records beside `carry_class`: `speed_mul`, `hands`, `push_pull` (pull back vs push
  ahead), `clips` (`use.drag.<class>`), floor friction feel. A use names its drag class as it names its carry class.
- The holder-limits curves (carry force, carry mass, drag mass, throw impulse per Strength) become one adapter record
  (`mw.physics.holder_limits`), coefficients as data.
- Reload: a changed mass or move rule applies to bodies on their next activation (a held one keeps its link until
  released); a headless test shows an edited `mass_kg` flips a chair from carry to drag.

**Synced hand-over (IN45b).** IN45 switches the link in one frame, so without clips the item jumps hands. The
hand-over becomes a two-role use (UE Contextual Animation's roles + warp points, Industry comparison): `give.<class>`
and `receive.<class>`, both aligned to one hand-over point between the two (warp target, from the giver's grip and
the receiver's reach), marks `offer` (giver's hand at the point), `exchange` (both hands on it: the receiver's grip
IKs onto the item, the link switches), `release` (giver's hand leaves). The clips are generated per role by
scrib-motiongen against the same point, so they meet. Data: the point's offset and the exchange window are fields of
the use.

## Tunables

Framework defaults; per-use data overrides where it has a field.

| Key | Unit | Default | Range | Source |
|---|---|---|---|---|
| `interact.use.grip_blend_s` | s | 0.15 | 0.0-1.0 | Guess |
| `interact.use.keep_max_wrist_deg` | deg | 60 | 0-120 | Guess |
| `interact.use.drop_velocity_mul` | ratio | 1.0 | 0-2 | Guess |
| `interact.use.bones_wait_s` | s | 0.5 | 0-2 | Guess (a started use waits for the host's first bone sample, OU5 / BG-209) |
| `interact.use.reach_s` | s | 0.8 | 0.05-1.5 | Guess, raised from Final IK's 0.3 s [FIK-S] with the tankard (owner OK 2026-12-07): the correction grows over the clip's own reach ("The clip leads") |
| `interact.use.let_go_halflife_s` | s | 0.18 | 0.02-1 | Guess: a hand whose target ends leaves it on a spring, its fingers opening ("The clip leads") |
| `interact.use.clip_blend_s` | s | 0.35 | 0.05-1 | Guess: blend between two use clips ("The clip leads") |
| `interact.use.stand_back_m` | m | 0.25 | 0-0.5 | Guess: how far back from the clip's own spot a blocked body may stand ("The clip leads") |
| `interact.use.body_reach_share` | ratio | 0.85 | 0.5-1 | Guess below `FullBody`'s comfortable reach 0.95 (`sf_anim/src/ik/full_body.rs`) ("Reach and place") |
| `interact.use.stand_share` | ratio | 0.8 | 0.5-0.95 | Guess: elbow bent at the grasp ("Stand pose") |
| `interact.use.trunk_reach_m` | m | 0.45 | 0-0.8 | measured: the humanoid's `FullBodyIk` (feet pinned) lands a grip 0.48 m past a 0.50 m arm under 2 cm, 4.7 cm off at 0.57 (`mw_graphs` `hand_reach::full_body_reach_limit`); added to `stand_share` of the arm, not the full arm (~0.1 m conservative); scaled with the body ("Stand pose") |
| `interact.use.stand_max_m` | m | 1.0 | 0.1-3 | Guess: the last metre after an errand's navmesh point ("Stand pose") |
| `interact.use.stand_within_m` | m | 0.05 | 0.005-0.3 | Guess ("Stand pose") |
| `interact.use.stand_turn_deg` | ° | 10 | 1-45 | Guess ("Stand pose") |

## Cost, net, save

- Cost: per active use one transform, at most two `HandIk` targets and one `keep` correction, all inside the
  existing graph ops; no new pass. Reload: a rebuild on file change only.
- Net: a use replicates as `(holder, prop, use id, phase)`; grips are data both sides have.
- Save: as the carry spec (a held prop saves at rest under the hand; the use is not saved, the AI plan re-runs).

## Build slices

Docs first lines are this spec; code rows go through the interaction lane. Generation of use clips (drink, sweep,
pull-out) is the animation lane's (AN27, AN29), against these records.

| Slice | Deliverable | Crate | Depends on | Verify |
|---|---|---|---|---|
| OU0 | Core types + the three record kinds, keypoint expressions over bounds, validation (`DataIssue` per bad row: unknown keypoint, pose, hand) | `sf_interaction` | IN48 | headless exact: TOML round trip; a mod layer patches one grip field; bounds expressions on two box sizes |
| OU1 | `ObjectUseData` resource, rebuild on `LiveRecords` change, `ObjectUseChanged` | `sf_interaction_bevy` | OU0 | headless: an override file changes a running use's grip on the next tick |
| OU2 | Attach at `attach`, second-hand `HandIk` feed, hand pose blend, `keep` rules, prop tracks, `on_interrupt` | `sf_interaction_bevy`, `sf_anim` op inputs | OU1 | headless: cup stays within `within` through a walk cycle; slide distance reached; interrupt drops; sanity: no NaN |
| OU3 | Pack data: hand frames + hand pose library for the humanoid skeleton, classes and uses for cup/tankard, bottle, chair, stool, broom, book, hammer, bucket; bindings to the pack's records | `mw_interaction`, base mod data | OU0 | exact: every bound record resolves a class; counts printed |
| OU4 | Resolved export command + motiongen reads it (pose fit hand targets, preview attach) | game CLI, scrib-motiongen | OU0 | exact: export round trip; motiongen selftest reads a grip |
| OU5 | Test scene `level-object-use`: table, cup, chair, broom; one NPC runs carry → drink → put down, pull out → sit; dev reload live | levels, `mw_exterior_bevy` | OU2, OU3, AN27 clips | reachability test over the scene's records; owner IN-OU |
| OU6 | Movables as data: `mass_kg`/material density, `move` (carry, drag, slide, fixed), `sf.interact.drag_class`, holder-limits curves as an adapter record; reload applies on next activation | `sf_interaction(_bevy)`, `sf_physics`, `mw_physics`, base mod data | OU3, IN6a | headless: an edited `mass_kg` flips a chair carry -> drag; the census drops the literals |
| IN45b | Synced hand-over: `give`/`receive` two-role use on one hand-over point, `offer`/`exchange`/`release` marks, receiver's grip IK at `exchange` | `sf_interaction_bevy`, `mw_walkers_bevy` | IN45, OU2 | headless: the item is in both hands only inside the window, never loose |

IN35 (player) and IN9 (NPC) build on OU2 instead of MG7b; MG7b's runtime grip table is this spec.

### As built

- **OU0 (2026-12-03)** `sf_interaction/src/object_use.rs` (tests `tests_object_use.rs`). File form `PropClassData`,
  `UseData`, `HandPoseData`, `HandFrameData`; compiled `ObjectUseTable::from_db(db, vocab)` → classes, uses, poses,
  frames + `DataIssue`s (new `Problem`s `UnknownKeypoint`, `UnknownPose`, `UnknownClass`, `UnknownUse`, `BadValue`).
  Field decisions: `grips` keys are `main` for one hand (`right`, `left`, `either`) and `left` + `right` for `both`
  (anything else skips the use); rotations `[x, y, z]` Euler degrees applied X, Y, Z; a grip's `at` / `pivot` is a
  keypoint name, else a bounds expression, else a point; `keep` names exactly one of `axis` (`up`, `down`, `±x`..) /
  `keypoint` (its direction from the class centre), `toward` = `world_up`, `world_down` or `bone:<point>`;
  `prop_motion` = `follow_hand`, `slide(axis, distance)`, `hinge(axis, at, angle)`, `none`; `then` = a use id or
  `slot:<verb>`. **Bounds expressions:** `anchor (±metres[x|y|z])*`, anchors `centre`/`center`, `top`, `bottom`
  (faces along `up`), `min_x`..`max_z`; an offset without an axis letter runs along `up` (`"bottom+0.02"`).
  **Hand poses** are authored for the right hand, joint rotations relative to the bind pose (or a one-frame clip);
  the left mirrors through the family's `sf.anim.hand_frame` `mirror` map. **`sf.anim.hand_frame`** (id = skeleton
  family): `left_bone`, `right_bone`, palm frames `left`/`right`, `mirror`, and named body `points` (`mouth` = a bone
  + offset) that `bone:<point>` targets name, so no skeleton bone name lives in a use. Skipping: a use whose class,
  grips or grip point is bad is skipped; an unknown pose drops to no pose, curl outside 0-1 is clamped, a bad `keep`
  rule or `then` is dropped, each with one issue.
- **OU1 (2026-12-03)** `sf_interaction_bevy/src/object_use.rs`: `ObjectUseData` (the table in an `Arc`, issues,
  generation), `rebuild_object_use_data` → one `ObjectUseChanged` when the table changed. The game's
  `mw_interaction_bevy::data::rebuild` (load and dev record reload, `exterior.rs` `reload_interaction_data`) rebuilds
  it from the same db over the interaction vocabulary and logs its skipped rows; so does the base mod's file once it
  is mounted from disk (`MwAdapter::with_builtin_from_disk`, dev builds).
- **OU2 (2026-12-03)** core maths `sf_interaction/src/use_run.rs` (`UseRun::advance` marks → edges, `prop_in_hand`,
  `hand_on_grip`, `faced_grip` pivot/twist, `keep_correction`, `track_offset`/`track_progress`); shell runtime in
  `object_use.rs`, `Update` set `ObjectUseSystems::Step` (per frame, not per tick: a prop must follow the drawn
  hand). **Inputs** the host writes: `ObjectUser` (skeleton family, handedness, tags for `users`), `HolderBones`
  (world frames of the hand bones and body-point bones), `UseClock` (the playing use clip's marks, as
  `UseTimeline`, and playhead). **Messages in** `StartUse`, `InterruptUse`; **out** `UseEnded` (`Released`,
  `Dropped { velocity }`, `Stowed`), `UseNext` (`then`), `UseWarning` (`UseProblem`: unknown use/class, no hand
  frame, missing bone, not a user, busy, **no clip**, **no `attach` mark**, `keep` unmet; once per run, the game
  logs them). **Outputs** `UseProp { world, placement: Rest | InHand { side, offset } | Track }` on the prop and
  `UseHands { ik, pose }` (hand bone world targets + weights, finger pose + `curl × blend`) on the holder. Marks
  replace events: the shell derives `attach` / `release` edges from the clip's marks and the playhead (deterministic,
  testable with synthetic timelines); windows gate `keep.during`. `keep` rules turn the carrying hand about its
  wrist up to `interact.use.keep_max_wrist_deg` (in rule order, sharing the budget) and the turned hand becomes
  that hand's IK target. **Not built:** the forearm share (`keep_max_forearm_deg` not declared: HandIk solves a
  position and a hand rotation, there is no forearm twist to drive); finger poses are an output only (the graph has
  no finger-pose layer yet: the host applies `UseHands.pose`, IN35/IN9); `hinge` tracks are computed but untested.
- **OU3 (2026-12-03)** pack data `bevyrrowind/crates/mw_mods/data/records/object_use.ron` (in `BASE_RECORDS`, so dev
  builds mount it from disk and hot-reload it): `sf.anim.hand_frame` `humanoid` (Bip01 hands; palm rotation from the
  rig's measured axes, fingers along the hand's local +X and the palm facing local -Z on every humanoid skeleton,
  `mw_graphs` tests/it/real_install.rs; palm offsets Guess), 6 hand poses (`flat_palm`, `wrap_cyl`, `pole_two_hand`,
  `hook_handle`, `pinch`, `flat_support`; curls Guess), 8 classes (cup, bottle, chair, stool, broom, book, hammer,
  bucket; tankards bind to `cup`), 14 uses, 15 bindings. **Bindings**: a def layer field `prop_class`
  (`DefData.prop_class`, `Layer.prop_class`; not overlaid on the def, so a layer with only it keeps the code default)
  reached through IN48's `sf.interact.bind` (prefix or class tag); `InteractionData::prop_class(facts)`.
  **Seat frame**: the host passes a seat's measured facing as the prop frame (front +Z), so `back_top =
  "top&min_z+0.03z-0.03"` and `pull_out` slides along -Z; bounds expressions gained `&` (several anchors) for it.
- **OU5a (2026-12-03)** grip lab, scene `level-grip-lab` (`bevyrrowind/levels/grip-lab.ron` + `.kit.ron`,
  `mw_exterior_bevy/src/level/grip_lab.rs`; bevyrrowind test-levels.md "Grip lab"): one loose item per table class on a
  greybox table, chair and stool beside it, Fargoth to fetch the bucket (`StartErrand` `Give(player)`, Alt+5); every
  `ObjectUseChanged` shows `object_use.ron reloaded: N uses, K issues` on the kit's toast. No clips: the owner tunes
  the guessed grips here live (check IN-OU-grip). Reachable: `grip_lab_tests.rs` over the real install.
- **OU5 (2026-12-03)** held-use sequence (`mw_walkers_bevy` `npc_hold.rs`, `held_host.rs`): `UseHeld { holder,
  use_id }` sets a `PendingHeldUse` and stops the running held use; `held_host::ends` turns a walker's `Stopped` use
  while it still holds into "start the next" (`HeldPresent.use_started` false), and the link starts the pending use
  (its class must be the held prop's) instead of the carry. Decided: no `then` chain for held uses (a `then` fires only
  on `release`, which would let go): a one-shot clip with no `release` ends at its clip's end (`Stopped`, warned only
  when the clip has no marks at all, BG-213) and the carry takes over; `release` lets go at rest and marks
  `Releasing` (the link starts nothing until the carrier let go). `place` keeps the last `HeldAttach` between two uses.
  Data: `cup.pick_up`, `cup.put_down` (grips as the carry, `layer: full`: the reach bends at the hips; Guess). Scene
  `level-object-use` (`levels/object-use.ron` + kit, `mw_exterior_bevy/src/level/object_use_lab.rs`; bevyrrowind
  test-levels.md "Object-use lab"). Measured on the baked clips: the hand never gets below 1.04 m nor more than 0.3 m
  ahead of the root, so the pick-up jumps ~0.18 m and the put-down drops the cup off a 0.80 m table (BG-215).

## Sources (read 2026-12-03)

- [SO] dev.epicgames.com/documentation/en-us/unreal-engine/smart-objects-in-unreal-engine---overview, ---quick-start
- [MW] dev.epicgames.com/documentation/en-us/unreal-engine/motion-warping-in-unreal-engine
- [CAS] dev.epicgames.com/documentation/unreal-engine/API/Plugins/ContextualAnimation/UContextualAnimSceneAsset (search summary)
- [FIK] root-motion.com/finalikdox/html/page10.html; [FIK-T] .../class_root_motion_1_1_final_i_k_1_1_interaction_target.html;
  [FIK-S] .../class_root_motion_1_1_final_i_k_1_1_interaction_system.html (read 2026-12-07)
- Read 2026-12-07 (`superfargoth/docs/research/interaction-anim-2026-12-07/02-hands-props-contact.md`): [PP]
  sites.google.com/view/realtime-animation-tips/tutorials/animation-procedural-power; [IW]
  .../tutorials/animation-interacting-with-the-world; [AIH] gamedeveloper.com/design/arrival-in-hell-dev-blog-5-picking-up-objects-with-ik;
  [META2] developers.meta.com/vr/blog/object-interaction-part-2-locomotion-and-held-objects/; [META3]
  .../object-interaction-part-3-releasing-objects/; [ISDK] developers.meta.com/horizon/documentation/unreal/unreal-isdk-hand-grab-poses/;
  [FBIK] dev.epicgames.com/documentation/unreal-engine/control-rig-full-body-ik-in-unreal-engine
- [UEF1] forums.unrealengine.com/t/weapon-hand-location-during-animations/210913; [UEF2] .../hand-ik-with-different-grips/1318018
- kPAM arxiv.org/abs/1903.06684; OakInk2 arxiv.org/abs/2403.19417; AffordPose github.com/GentlesJan/AffordPose;
  HOIDiNi arxiv.org/abs/2506.15625; CHOIS github.com/lijiaman/chois_release; GRAB/GOAL github.com/otaheri
- Bevy: github.com/bevyengine/bevy examples/asset/hot_asset_reloading.rs; bevy_mod_inverse_kinematics README
