# Foot steps: a body that stops, starts or shifts steps, it never slides

Status: spec 2026-12-25 (lane `moves`). Part of [locomotion.md](locomotion.md) "Turns, starts, stops and pivots". Switch
`anim.steps.on` (stops), `anim.steps.start_phase` (starts) and `anim.steps.clip_parts` (first and last step out of the walk's clip), off in the game until the owner's look and cost.

## The fault
A mover stops within 12 cm (player) to 60 cm (a walker), in the middle of any stride. The stand has the feet side by side, so both feet
go from the stride to the stance in the 0.15 s of the gait join, on the ground: the slide. A start is the same the other way round: the
walk begins at the clip's first frame, wherever the feet are.

## What the player gets
1. **Settle steps** (every body, no clip): when a standing state takes over, a foot near its new place stays where it is; one further off
   is lifted and set there, one foot at a time. A foot already in the air goes first, else the one with the longer way. The same when
   a small turn or a push leaves a standing foot too far behind.
2. **Start on the right foot**: the walk is entered at the point of its cycle whose feet are nearest to where they stand now.
3. **Clips where the way is long enough**: walk start, stop left / right and half-turn, for path walkers, by the clip's own distance
   (`DistanceMatchSpec` and `stop.rs` exist). The states are rows of the graph file. A body without the clip has 1 and 2.

## Industry comparison
Code opened on 2026-12-25; talks and Epic's pages were blocked in that session (not cited).
| Who | What it does |
|---|---|
| [ALS-Refactored](https://github.com/Sixze/ALS-Refactored/blob/25201895ab2e/Source/ALS/Private/AlsAnimationInstance.cpp) `RefreshDynamicTransitions` | Standing: a locked foot over 8 cm from its target plays a one-foot step clip (rate 1.5, blend 0.2 s: `AlsDynamicTransitionsSettings.h`); both over: the one further off first |
| [Overgrowth](https://github.com/WolfireGames/overgrowth/blob/245fe4828631/Data/Scripts/aschar.as) `HandleFootStance` | No clip: past 10 cm a foot travels to its target, led by the velocity, `max(2, 1.5 v + 1)` steps a second, lifted at most 0.1; the other goes when it has landed |
| [Motion-Matching](https://github.com/orangeduck/Motion-Matching/blob/57b7250e0d34/controller.cpp) (Holden) `contact_update` | A locked foot 0.2 m from the animated one lets go and glides back by inertialization: what we do today |
| [OpenMW](https://github.com/OpenMW/openmw/blob/6b464b5f3620/apps/openmw/mwmechanics/character.cpp) | Scales the walk's playback by speed over the clip's speed; we have that (`SpeedMatch`) |

Ours is Overgrowth's rule (it needs no clip, so every rig and mod has it) with the threshold and the order of ALS.

## Reuse check
Bevy has no foot placement. Nothing to link: ALS is Unreal C++, Overgrowth a script of its engine. The rule is small and belongs to the one owner of
the feet, `FootPlacement` (`sf_anim_graph/src/procedural.rs`), beside its locks. Ideas only, no code taken over. In the engine already: locks, `hold`, probes,
distance-matched players, `stop.rs`; the clips of 3 are the owner's kept takes (ANIM-21).

## Owner
Page with the options: `docs/reviews/sheet-foot-steps-2026-12-25.html`. **Answered 2026-12-25: C** ("clips where they fit, small computed steps for the rest"); the player's own
character does NOT stop more slowly. So 1, 2 and 3 are all wanted; still off in the game until the look and the cost. Earlier words: 2026-11-12, starts,
stops and pivots wanted; 2026-12-08, the turn clips: "it's good but they have this little 'jolt' at the end".

## Design of 1
- Per leg: *wait* (stays at its spot in the world), *swing* (spot to target over `anim.steps.time_s`, eased, on an arc), *rest* (stays, until the blend is over and it becomes a common lock).
- Begins when a state switch lands in a stance (every leg's contact curve on, no gait or montage of its own footwork) and in a stance when a lock lets go.
- The target is the foot of the new state before the blend, led by what is left of the braking (`v² / 2a`, at most `v` times the step's rest).
- A waiting foot goes at once when its leg would be stretched past its reach. A gait, a jump, physics or a teleport ends it all into the common release.
- Tunables `anim.steps.*`: `on`, `min_m` (under it the foot just stays), `time_s`, `height` (share of the way), `height_max_m`.
- Presentation only: nothing reaches the tick state.

### As built (2026-12-25, `sf_anim_graph/src/foot_steps.rs`)
- *Wait* and *rest* are one state, a foot on its spot; each update asks anew whether it has to go. At most a third of the legs is in the air (one of two).
- A switch with every foot off the ground (a landing) starts no steps. A foot whose heel is up stands on its toe, not its ankle.
- A foot twisted 70 degrees (twice `hold_angle`) under a fast turn goes at once, as a stretched leg does.
- The end goes on at the drawn foot's own speed: let go from rest, the glide took it over at twice the change of speed.

## Design of 2, as built (2026-12-25, `sf_anim_graph/src/instance/starts.rs`)
Switch `anim.steps.start_phase`, off. Decided by the agents, owner to confirm.
- When: a looping gait's first update, no gait and no member of its sync group before it, a foot on the ground in the last pose. Walk <-> run keeps its join.
- What: the cycle is sampled at 32 poses once; of 64 points the one with the least squared foot distance wins (Holden's measure, over one cycle). A foot in the air counts
  `anim.steps.start_swing` of one on the ground; one that stands now and is past the middle of its swing counts more and more by where it lands.
- The first swing lacks the rise the cycle had before that point, so the foot is lifted over its way by the settle step's rule (`height`, `height_max_m`), at the clip's own pace.
- A tie keeps the first point found, so a crowd's variety holds. Under a `Mirror` node: as before.

## Design of 3: the engine's half, as built (2026-12-25, `sf_anim_graph/src/instance/parts.rs`)
Decided by the agents, owner to confirm. The game's half is below.
- The first and the last step are states, each one distance-matched `Clip` cut from the gait's own clip (`Start` curve before the loop, `Stop` after it).
- `WayFits(share)` (condition): the metres gone or left lie on the target's curve within that first share of its moving time, and the body goes the way
  the clip's root goes. The part begins where the way is, at its own pace. Else the state is not entered and the settle steps do it.
- `PhaseNear(x, within)` (condition): a stop part has one pair of feet, those at the loop's end.
- `at` on a transition: the target's loops begin at that point of the cycle, also under a `Switch`; the search of 2 leaves them alone.
- Feet held by settle steps let go while a part plays; they begin as it goes over into the stand.
- `Stop` parts rest at their last moving frame and never report `Finished`: leave them on "not moving".
- A part that is an optional clip and has no distance curve (cooked in place) drops as a missing clip does.

### The game's half, as built (2026-12-25)
- Switch `anim.steps.clip_parts`, off; a graph names it by a parameter's `switch` (`sf_anim_bevy/src/param_switch.rs`).
- Metres: `sf_controller_bevy/src/way.rs` `WayMeter`, one for walkers (`feed_animators`) and the player (`mw_player_bevy/src/avatar.rs`): gone since the body
  stood; left = `stop_offset` with the ground's springs, and what the drawn root is behind the mover. It counts only while the intent asks for no motion.
- Curves: `mw_anim::distance_rules`, for the `@head` and `@tail` of walk, run and sneak groups. The next bake cooks them (both rule versions 5).
- Rows: `mw_humanoid.animgraph.ron`, states `walk_off.*` and `walk_out.*` for the stances `none`, `1h`, `2w` and the first step of `2c`, whose walks begin and end in
  the standing pose (`docs/research/realdata/9-first-last-step.md`). `hh` begins 5 cm off it, `2c` ends 16 cm off. One more stance is rows in the file. Not while strafing, sneaking or with the new loops.
- No rows for a run: a body sets off and comes to rest below the run's speed, so such a state would never be entered.
- The player stops within 12 cm, shorter than the clip's last step: the settle steps do it. A first step plays.
- A last step that travels backwards (the women's) is refused by the direction.

### Strides fitted to the stop, as built (2026-12-25, `parts.rs` `fit_strides`)
A last step needs one pair of feet, and a stop comes at any point of a stride: only one stop in four had it. Who walks to a place knows where it ends.
- `LocomotionIntent::stop` (`StopAhead`: metres to the stop, and the last of them it coasts), from `PathFollower`; the feed gives it to `UpdateInputs::stop`. The mover never reads it: where and when a body stops is unchanged.
- The cycle runs up to `anim.steps.fit_pace` (0.12) faster or slower, so that `PhaseNear`'s point falls where the way left is the part's own; worked out anew each update. The feet slip under it
  by that share of a stride at most, which the foot locks hold. Out of reach (a short way): nothing changes and the settle steps do it.
- A state machine without such a last step, or with it switched off, plays as before, bit for bit. The player has no known stop, so nothing changes for them.
- Not done: the kept takes for walk start, stops and the half-turn on the move (ANIM-21); their files are on the laptop only, and a half-turn needs a mover that brakes and reverses (locomotion.md).

## Tests
Fitted strides: `tests/parts.rs`: of 60 moments to brake the last step plays at 16 with the stop unknown, 30 after a 1.5 m walk, 60 after 5 m. The stop said: `path_follower_knows_the_stop_ahead`.
Parts in the shipped graph: `mw_graphs/src/step_tests.rs` (made-up walk, a stop over half a metre: 17 of 60 moments to brake find the right foot).
Parts: `tests/parts.rs`, a made-up clip `trot`. Slide of the standing foot: start 7.6 cm with the part, 21.8 without; stop 5.1 and 14.2, where the part plays (16 of 60 moments to brake).
Starts: `tests/starts.rs` (the standing foot stays, the other clears the ground; off the same bit for bit; a sync join keeps its phase).
Made-up biped: a stop out of a stride; no foot on the ground moves, one foot in the air at a time, both end in the stance; off: as before, bit for bit.
