# Parkour, PK0 to PK3 (branch `claude/after-parkour`, lane people)

Row `parkour` of `NEXT.md`, spec `superfargoth/docs/specs/parkour.md`. **Nothing works yet.** Beside this file lies `parkour-drive.rs.txt`: the logic of
the moves, a draft that was never compiled or tested and is in no crate. Read against the code of `claude/after` on 25 December.

**Design (decided by the agents, owner to confirm).** No move of its own in Rust. A move rule gets one new field, `drive`, with two kinds:
- `Glide`: keeps the speed it starts with, plus a boost, less a brake. Slide, long jump, roll on landing and jump off a wall are four records of it.
- `WallRun`: along a sensed wall, gravity comes in slowly.
Built-up sprint speed is state beside it. Numbers of a move are in its record; `move.freerun.*` tunables scale them, `move.freerun.enabled` is the live switch, off.
No new key: crouch going down at a sprint, or in the air shortly before landing, is a `Down` press (`ActionClass::Down` exists).

**Steps**
1. `sf_action`: draft to `src/drive.rs`, `mod`, exports. `MoveRule.drive: Option<Drive>` (serde default; valid only with `Owner::Sim`), `ExitOn::Spent`, `ProbeNeed::Wall`
   (its reader `Facts::entry`; `forward_ok` matches on the obstacle probe), `CharacterParams.freerun` (it is serialised: `#[serde(skip)]`), `ActionState.freerun` (`#[serde(skip)]`, the save format is
   frozen), `Sense.wall`, `Sense.low_ceiling`, `ActionOutput.body_height` and `.rise` (reset each tick). Every rule with a `drive` is refused while the switch is off.
2. `step.rs` `step`: `command` before the buffer (adds `Down` to `pressed`), `build` after `update_mode`, `start` in `start`, `quicken` on the sprint intent, `drive` after `out.intent`. An airborne Jump
   goes to `timers.jump_pressed`, not the buffer: during a wall run it must latch. `stumble` on `land.hard`. While the ceiling is low the slide takes no cancel and no exit.
3. `sf_action_bevy` `step_actions`: the probes exist, `ContextQuery::WallBeside` and `Ceiling` (`sf_controller/src/context.rs`); ask only with the switch on, airborne or sliding. `move_bodies`: `rise`
   into `loco.vertical_speed`, `body_height` into a copy of the mover's params (kept low while there is no room).
4. Rules in a new file `superfargoth/base/framework/rules/freerun.ron`: `move.slide`, `jump.long` (rank over `air.jump`), `land.roll` (rank over `land.hard`), `wall.run` (`auto_in: [FreeRun]` needs
   request classes; the running jump must have its `Cancel(Move)` open), `wall.jump` (`from: wall.run`). Hosts read rule files by a fixed list: `PlayerFiles.rules: [String; 3]` in `mw_player_bevy/src/lib.rs`,
   and the sample.
5. The host writes the tunables into `CharacterParams`: `mw_player_bevy/src/camera_tune.rs` `tune_bodies` is the pattern; players only. `CATALOG` in `mw_devtools_bevy/src/perf/tunables.rs`.
6. Clips: UAL2 `Slide_Start/Loop/Exit`, `WallRun_L/R_Loop`, UAL1 `Roll`; slots in `bevyrrowind/base/animation/sources.ron`, `TRAVERSAL_SLOTS`. Not looked into: how the avatar shows a clip for a Sim move. The two
   packs are LFS pointers in the cloud. Without a clip the body slides standing.
7. Level `parkour-lab` with its kit, scene `level-parkour` (pattern: `climb-lab`): gaps 2 to 6 m, long and short walls, a slope, a beam at 1.2 m, lips 2 to 4 m.

**Read against the code again (25 December, 12:00; still nothing built)**
- Do not read `rule.rs`, `step.rs`, `sf_action_bevy/src/lib.rs` and `context.rs` whole: that alone costs a third of a session. The places are named here.
- Switch off = the same ticks: a rule with a `drive` must be skipped in the candidate loop of `step` (the `continue` at its top), not refused in `Facts::entry`: a refusal is logged in `ActionOutput::refusals` and would change the output.
- A slide with `windows: Unrestricted` does not last: with the stick held, `auto_ok` is true (`cancel` holds `Move`) and the automatic `loco` rule takes over on the next tick (`gates` in `windows.rs`).
  `Committed` lasts, but then a jump cannot break the slide off. So a drive needs to say which classes may break it off (a list on the rule, read where `step` takes `g.cancel`). This holds for `wall.run` too.
- The roll: `forced(r)` asks for no request classes, so `land.roll` with `classes: [Down]` in the category `Landing` is a normal request; `Down` is in `ClassSet::LATCHABLE`, and `air.jump` and `air.fall` accept it.
- `MoverParams` has no crouched height in use (`move_bodies` hands `&body.params` to the mover): the lower body needs its own copy of the params for that tick, as step 3 says. The copies must outlive `items`.
- `Sense` is built in one place in the shell (`step_actions`) and has a `Default`; tests use `..Sense::default()`.

**Tests to write:** off = the same ticks as before; speed grows and a turn costs it; the slide ends, goes on under the beam, comes out standing; the long jump clears a gap the plain one does not; a short wall refuses;
both views give the same ticks.
**Later:** stamina, skill and load, fall damage less with a roll, view tilt, the toggle setting of crouch (a second slide needs two presses).
