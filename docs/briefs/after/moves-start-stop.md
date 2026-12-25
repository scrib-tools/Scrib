# moves: stops that step, starts on the right foot (scene `level-steps`)

In plain words: start `level-steps`, watch the feet of four people who walk a short way and stop, over and over. With `Step into the stance` on (Insert
opens the panel) each foot stays on the ground and is then set into the stance, one after the other. With `Set off on the nearer foot` on, one foot stays
where it is when somebody sets off and the other steps. Both off: the feet slide, as today.

## What works
Designs 1 and 2 of `superfargoth/docs/specs/foot-steps.md`, for every animated body, the player too. Off in the game, on in the scene.
- Stops: `sf_anim_graph/src/foot_steps.rs`, `anim.steps.on`, `min_m`, `time_s`, `height`, `height_max_m`.
- Starts: `sf_anim_graph/src/instance/starts.rs`, `anim.steps.start_phase`, `start_swing`. Made-up biped: the standing foot goes 1.2 to 2.5 cm in the first 0.2 s, before 12 to 38 cm.
Time, height and `start_swing` are guesses.

## What nobody has seen
Any of it. Proven on a made-up two-legged body only; more legs take the same code and have no test.

## What was tested
Clippy `-D warnings --all-targets` clean: `sf_anim_graph`, `sf_anim_bevy`, `mw_walkers_bevy`, `mw_devtools_bevy`, `mw_exterior_bevy`, `bevyrrowind`.
On 2d29ba7af (merge with `claude/after`): `sf_anim_graph` with `bake` 172 pass, `sf_anim_bevy` 21, `mw_graphs` 59 (17 ignored), `mw_walkers_bevy` `foot_steps_tests` 2,
`mw_exterior_bevy` `level::foot_steps_tests` 3 (its live half returned at once: no Morrowind files). On the merge before it (2dd090deb): the `*_tests` modules
of `mw_walkers_bevy` 302 pass, `mw_exterior_bevy` `kit` 12. Censuses, wiki refs and the tunables catalog green.
**Not run:** `sf_controller_bevy` (the script allows three whole crates an hour), `mw_devtools_bevy`, the rest of `mw_exterior_bevy`, CI, hakari, deny.

## What is next
1. The owner's look, then the cost in the running game (`ab anim.steps.on true,false` and `ab anim.steps.start_phase true,false`, camera still).
2. Design 3, the first and last step out of the walk's own clip: **not begun**. Seen in the code: `mw_graphs/src/source.rs` cooks `Group@head` and
   `Group@tail` for any group with a loop, and the graph has `optional_clips`, so the rows fit into `mw_humanoid.animgraph.ron` behind a bool parameter
   that is off. Open: a state left at the phase its part ends on (the loop's first frame for `@head`), proven under made-up names first; the real parts
   are short (0.13 to 0.20 s in, `docs/research/realdata/3-clips.md`): compare with design 2 in the scene.
3. Row `moves-slope`: **not begun, no branch**. First case: settle steps on a slope and across a stair edge. A slope along the way has a test
   (`the_feet_land_on_a_slope`), stairs have none.
4. Rows `moves-first-person` and `moves-slide`: not begun (`moves-slide` touches lane `people`'s parkour).

## Lines for the shared files
- CHANGELOG: `2026-12-25 (animation): a body that stops or turns on its spot can step into its stance instead of sliding (anim.steps.on), and one that sets off starts on the foot that stands (anim.steps.start_phase); both off; scene level-steps, ANIM-24. Not seen in the game.`
- ROADMAP: settle steps and start on the right foot built, off, awaiting owner (ANIM-24); the start / stop clips open.
- DECISIONS: `2026-12-25: a standing foot that must go elsewhere steps by a rule (Overgrowth's, with ALS's threshold), no clip needed, so every rig has it (decided by the agents, owner to confirm).`

## For the laptop
1. `bevyrrowind bake`, then `bash bevyrrowind/tools/owner_launch.sh scene level-steps` (questions: `visual-checks/anim.md`, ANIM-24).
2. `bash bevyrrowind/tools/cargo_turn.sh test -p mw_exterior_bevy --lib foot_steps_tests -- --nocapture`: every NPC must begin steps; the test skips without the files.
3. The sha256 of the kept takes of pivots1 for `bevyrrowind/base/animation/sources.ron` (design 3): walk.start 00, walk.stop.left 00, walk.stop.right 00,
   walk.pivot.180 00 (`sha256sum` on each file in `animation packs/generated/pivots1`).
4. Do starts and stops in first person look calm with both on? The hips may dip while a foot waits.
