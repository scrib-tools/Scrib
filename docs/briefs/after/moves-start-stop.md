# moves: stops that step, starts on the right foot (scene `level-steps`)

Start `level-steps`: four people walk a short way and stop, over and over. With `Step into the stance` on (Insert
opens the panel) each foot stays on the ground and is then set into the stance, one after the other. `Set off on the nearer foot`: one foot stays when
somebody sets off, the other steps. Both off: the feet slide, as today.

## What works
Designs 1 and 2 of `superfargoth/docs/specs/foot-steps.md`, every animated body. Off in the game, on in the scene.
- Stops: `sf_anim_graph/src/foot_steps.rs`, `anim.steps.on`, `min_m`, `time_s`, `height`, `height_max_m`.
- Starts: `sf_anim_graph/src/instance/starts.rs`, `anim.steps.start_phase`, `start_swing`.
Time, height and `start_swing` are guesses.

Nobody has seen any of it; proven on a made-up two-legged body only.

## What was tested
fa7fb3317 (merge with `claude/after`): `sf_anim_graph` with `bake` 178 pass (3 ignored), `sf_anim_bevy` 21, `mw_graphs` 59 (17 ignored). a64feae23: clippy
`--all-targets` of these and `mw_bake`. Censuses, wiki refs, catalog green. 2dd090deb (older): `mw_walkers_bevy` 302, `mw_exterior_bevy` `kit` 12. The merge after:
`check -p bevyrrowind`, `sf_anim_graph`. **Not run:** `sf_controller_bevy`, `mw_bake`, `mw_devtools_bevy`, CI. Graph format 25 (was 24): the next bake compiles every graph anew.

## What is next
1. The owner's look, then the cost in the running game (`ab anim.steps.on true,false` and `ab anim.steps.start_phase true,false`).
2. Design 3, first and last step out of the walk's own clip: **engine half built** (`sf_anim_graph/src/instance/parts.rs`, spec "Design of 3"), **the game's half not
   begun**: nothing plays it, no switch, nothing to see. In this order:
   - Curves: `distance: Some(DistanceRules::new(Start | Stop))` for `@head` / `@tail` in `ClipPart::rules` (`mw_graphs/src/source.rs:76`) and `GroupInfo::rules`
     (`mw_bake/src/anim.rs:306`), not for jump and knockout; raise the bake versions so old parts are cooked anew.
   - Metres: `AnimParamNames` (`sf_controller_bevy/src/lib.rs`, `feed_animators`) gets `way_left` (minus `sf_controller::stop_offset`'s length with
     `MoverParams::footing()` while the intent asks for no motion, else -1000) and `way_gone` (since it stood), times the inverse body scale; names in `mw_walkers_bevy` `walkers.rs:1227`.
   - Switch: a bool in `sf_anim_bevy/src/param_switch.rs` `SWITCH_TUNABLES` (`anim.steps.clip_parts`, false), named by a parameter's `switch` in the graph.
   - Rows: one state per stance and gait (`WayFits` takes no `Switch` as its target), `optional_clips` `"WalkForward@head": None`; not while `strafing` or `new_loops`; the group
     beside `moves`, not in it (`all_moves -> moves` would leave a part at once), with its own rules to air, idle, turns, sneak and swim. Pattern: `sf_anim_graph/src/tests/parts.rs`.
   - Panel row in `steps.kit.ron`, `--set` in the scene, a test through the switch.
   Known limits: one stop part has one pair of feet, so about one stop in four takes it (made-up clip); women's stop travels backwards (`3-clips.md`), `WayFits` refuses it.
3. `moves-slope`, `moves-first-person`, `moves-slide`: **not begun and free**. Slope: first the settle steps on a slope and across a stair edge (`the_feet_land_on_a_slope`
   exists, stairs have no test). `moves-slide` touches `people`'s parkour.

## Lines for the shared files
- CHANGELOG: `2026-12-25 (animation): a body that stops or turns on its spot can step into its stance instead of sliding (anim.steps.on), and one that sets off starts on the foot that stands (anim.steps.start_phase); both off; scene level-steps, ANIM-24. Not seen in the game.`
- ROADMAP: settle steps and start on the right foot built, off, awaiting owner (ANIM-24); start / stop parts: engine half built, game rows open.
- DECISIONS: `2026-12-25: a standing foot that must go elsewhere steps by a rule (Overgrowth's, ALS's threshold), so every rig has it (agents, owner to confirm).`

## For the laptop
1. `bevyrrowind bake`, then `bash bevyrrowind/tools/owner_launch.sh scene level-steps` (questions: `visual-checks/anim.md`, ANIM-24).
2. `bash bevyrrowind/tools/cargo_turn.sh test -p mw_exterior_bevy --lib foot_steps_tests -- --nocapture`: every NPC must begin steps; the test skips without the files.
3. Do starts and stops in first person look calm with both on? The hips may dip while a foot waits.
