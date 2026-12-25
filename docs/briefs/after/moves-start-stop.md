# moves: stops that step, starts on the right foot, first and last step (scene `level-steps`)

Start `level-steps`: four people walk a short way and stop, over and over. Insert opens the panel. `Step into the stance`: each foot stays on the
ground and is then set into the stance, one after the other. `Set off on the nearer foot`: one foot stays when somebody sets off, the other steps.
`First and last step from the walk's own clip`: the walk begins with the step the clip has before its loop, and ends with the one after it, where the
way and the feet fit; `Strides change by at most this` lets them lengthen or shorten a little on the way so that the feet do fit. All off: the feet slide, as today.

## What works
**The owner answered the page on 25 December: C** (clips where they fit, small steps for the rest; the player does not stop more slowly). Built so.
- Strides fitted to a known stop: `parts.rs` `fit_strides`, `LocomotionIntent::stop` from `PathFollower`, `anim.steps.fit_pace` 0.12 (acts only with `clip_parts`).
Designs 1, 2 and 3 of `superfargoth/docs/specs/foot-steps.md`, every animated body, the player too. Off in the game, on in the scene.
- Stops: `sf_anim_graph/src/foot_steps.rs`, `anim.steps.on`, `min_m`, `time_s`, `height`, `height_max_m`.
- Starts: `sf_anim_graph/src/instance/starts.rs`, `anim.steps.start_phase`, `start_swing`.
- First and last step: `anim.steps.clip_parts`. Engine `sf_anim_graph/src/instance/parts.rs`; metres `sf_controller_bevy/src/way.rs`; curves `mw_anim::distance_rules`;
  rows `walk_off.*`, `walk_out.*` in `mw_humanoid.animgraph.ron`, stances `none`, `1h`, `2w`, `2c` (first step only). One more stance: its states, nodes and `optional_clips`, in that file.

Nobody has seen any of it; proven on made-up bodies only. Known limits: on the made-up clip 16 of 60 stops find the right foot by chance, 30 after a 1.5 m walk to a known place, 60 after 5 m; the women's last
step goes backwards in the data and is refused; the player stops in 12 cm, too short for the clip's last step; no parts for a run (never entered).

## Red in the last cut (`ci/after24`, d938c2221), repaired in `claude/after`
`level::foot_steps_tests::the_panel_has_the_switch_and_its_sliders_and_no_key` (`mw_exterior_bevy`) lists six rows, the panel has seven since `fit_pace` came in.
Only the test is wrong. Repair: `git cherry-pick 272f2a85d` (one line, for a cut that lacks it).
Checked 25 December, 21:40, on c2475b3ea (`claude/after` of 21:05 plus this line): `mw_exterior_bevy` `level::foot_steps_tests` 3, all pass. Still missing in `ci/after26` too.
`test (2)` of `ci/after24` named it at 21:39, so the repair went into `claude/after` with this merge. **The cuts up to `ci/after26` do not have it:** they need 272f2a85d.

## What was tested
25 December, 20:55, on 83fb7ef95: `mw_exterior_bevy` `foot_steps_tests`, `kit::tests`, `gait_lab` 7; `mw_walkers_bevy` `foot_steps_tests` 3 and its drive, moves, performer,
directives, crossing and follow tests 76, all pass. The rest of both crates not run.
Fitted strides, on cdb3bcb8f: clippy of the whole workspace with `--all-targets`; `sf_anim_graph` with `bake` 181 (3 ignored), `sf_controller` 134, `mw_walkers_bevy` `foot_steps_tests` 3; one merge
earlier `sf_controller_bevy` 16, `mw_graphs` `step_tests` 4. Not run: the rest of `mw_walkers_bevy`, `sf_nav_bevy`, `sf_people_bevy`, CI, hakari, deny. No test over a real person or in the level.
74c017522 and the clippy fixes after it: `sf_controller_bevy` 16 (1 ignored), `mw_graphs` `step_tests` 4, `sf_anim_graph` `parts` 7, `mw_player_bevy`
`tests_avatar` 22, all pass; clippy `--all-targets` of these, `sf_anim_bevy`, `mw_anim`, `mw_bake`, `mw_walkers_bevy` clean; `check -p bevyrrowind`; censuses, catalog, wiki refs.
7c0988c94 (older): `mw_bake` `anim` 7 of 8; `the_climb_and_use_slots_cook_from_the_bundled_pack` fails where `UAL1_RM.glb` is only an LFS pointer.
Before the merges: `sf_anim_graph` with `bake` 180 (3 ignored), `mw_walkers_bevy` `foot_steps_tests` 3.
d7470e02b and the panel fix after it: `mw_exterior_bevy` `foot_steps_tests` 3 (the one over real bodies skips), `mw_devtools_bevy` `tunables` 13. **Not run:** the rest of both, CI.

## What is next
0. The other half of C, the kept takes of 7 December (walk.start 00, walk.stop.left 00 / right 00, pivot 00): their files and sha256 are on the laptop only. See "For the laptop" 5.
1. The owner's look, then the cost in the running game (`ab anim.steps.on true,false`, the same for `start_phase` and `clip_parts`).
2. `moves-slope`, `moves-first-person`, `moves-slide`: **not begun and free**. Slope: stairs have no test yet. `moves-slide` touches `people`'s parkour.

3. For the row `level-hosts-home`: `bevyrrowind/crates/mw_exterior_bevy/src/level/gait_lab.rs` needs one thing of the game, `mw_game_core::player::PlayerBody`
   (line 7, to find the player's `ActionCharacter` in `apply_pace`). All else in it is `sf_*`. Its tests also use `mw_base`, `mw_player_bevy` and `mw_devtools_bevy`.

## Lines for the shared files
- CHANGELOG: `2026-12-25 (animation): a body that stops or turns on its spot can step into its stance instead of sliding (anim.steps.on), one that sets off starts on the foot that stands (anim.steps.start_phase), and the walk's own first and last step play where they fit (anim.steps.clip_parts); all off; scene level-steps, ANIM-24.`
- ROADMAP: settle steps, start on the right foot, first and last step built, off, awaiting owner (ANIM-24).
- DECISIONS: `2026-12-25: a standing foot that must go elsewhere steps by a rule (Overgrowth's, ALS's threshold), so every rig has it (agents, owner to confirm).`

## For the laptop
1. `bevyrrowind bake` (every humanoid graph compiles anew), then `bash bevyrrowind/tools/owner_launch.sh scene level-steps` (questions: `visual-checks/anim.md`, ANIM-24).
2. `bash bevyrrowind/tools/cargo_turn.sh test -p mw_exterior_bevy --lib foot_steps_tests -- --nocapture`: every NPC must begin steps; the test skips without the files.
3. Answered: the stances' clips (`docs/research/realdata/9-first-last-step.md`). Khajiit and Argonians go 0.7 m in 0.07 s on their way out: does their last step look like a jerk?
4. Do starts and stops in first person look calm with all three on?
5. `sha256sum` of the kept `walk.start`, `walk.stop.left`, `walk.stop.right` takes in `animation packs/generated/pivots1`, for rows in `bevyrrowind/base/animation/sources.ron` like `loco.turn.left.90`.

MERGED: claude/after-moves-start-stop
