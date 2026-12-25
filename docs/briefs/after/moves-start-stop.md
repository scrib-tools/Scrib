# moves: stops that step (scene `level-steps`, switch "Step into the stance", `anim.steps.on`)

In plain words: start `level-steps`, watch the feet of four people who walk a short way and stop, over and over. With the switch on (Insert
opens the panel) each foot stays on the ground and is then set into the stance, one after the other; off, both slide there, as today.

## What works
Slice 1 of `superfargoth/docs/specs/foot-steps.md`, for every animated body, the player too. Off in the game, on in the scene. After a stop, and when a
turn on the spot or a push leaves a standing foot too far behind, the foot is lifted and set down (`sf_anim_graph/src/foot_steps.rs`).
Five live numbers: `anim.steps.on`, `min_m`, `time_s`, `height`, `height_max_m`; time and height are guesses.

## What nobody has seen
Any of it. No real clip, no graphics card, no Morrowind files here: proven on a made-up two-legged body only. Creatures with more legs take the same
code (at most a third of the legs in the air) and have no test.

## What was tested
On the merge with `claude/after`: clippy with `-D warnings` of `sf_anim_graph` (with `bake`), `sf_anim_bevy`, `mw_walkers_bevy`,
`mw_devtools_bevy`, `mw_exterior_bevy` clean; `sf_anim_graph` whole, 166 pass (the new ones: a stop at rest, short and long, a foot in the air first, near
feet stay, a turn, a slope, a walk begun in mid-step, off = the other numbers change nothing); `mw_exterior_bevy` the scene's files and the kits, 17 pass
(one merge earlier). Before the merges: the override test in `mw_walkers_bevy`. Censuses green; the tunables catalog names one fault that is not of this branch:
`character.human.enabled` (`sf_human/src/settings.rs`) is missing from it.
**Not run:** the scene's live test (it returned at once: no Morrowind files), `sf_anim_bevy`, `sf_controller_bevy` and `mw_graphs` tests, CI, hakari, deny.

## What is next
1. The owner's look, then the cost in the running game (`ab anim.steps.on true,false`, camera still).
2. Design 2 of the spec: the walk starts at the point of its cycle nearest to where the feet stand. Not begun.
3. Design 3, the start, stop and half-turn clips: waits for the page `docs/reviews/sheet-foot-steps-2026-12-25.html`.

## Lines for the shared files
- CHANGELOG: `2026-12-25 (animation): a body that stops or turns on its spot can step into its stance instead of sliding (anim.steps.on, off; scene level-steps, ANIM-24). Not seen in the game.`
- ROADMAP: settle steps built, off, awaiting owner (ANIM-24); start on the right foot and the start / stop clips open.
- DECISIONS: `2026-12-25: a standing foot that must go elsewhere steps by a rule (Overgrowth's, with ALS's threshold), no clip needed, so every rig has it (decided by the agents, owner to confirm).`

## For the laptop
1. `bevyrrowind bake`, then `bash bevyrrowind/tools/owner_launch.sh scene level-steps` (questions: `visual-checks/anim.md`, ANIM-24).
2. `bash bevyrrowind/tools/cargo_turn.sh test -p mw_exterior_bevy --lib foot_steps_tests -- --nocapture`: every NPC must begin steps; the test skips without the files.
3. The sha256 of the kept takes of pivots1 for `bevyrrowind/base/animation/sources.ron` (design 3): walk.start 00, walk.stop.left 00, walk.stop.right 00,
   walk.pivot.180 00 (`sha256sum` on each file in `animation packs/generated/pivots1`).
4. Do the stops of a body in first person look calm with the steps on? The camera does not follow the feet, but the hips may dip while a foot waits.
