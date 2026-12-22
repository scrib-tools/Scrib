# Map for rows 2 to 4: who moves whom, and how a body crosses a link

Read from the code on 2026-12-22, before row 1; line numbers have moved since. Rows 1 and 2 (framework side) are built: see the pull request. Removed with this folder by the last slice.

Map for lane-climb rows 2, 3 and 4. I only read code: nothing was edited, built or run. `git status` was clean when I looked, so the sf_nav lines below are from before the other agent's edits. Items marked **unverified** need a check before you build on them.

Path prefixes: `SF` = `superfargoth/crates`, `MW` = `bevyrrowind/crates`.

## 1. Who moves whom

| Kind | Moved by | Runs sf_action rules? |
|---|---|---|
| Ambient walker (NPC or creature) | `Mover` + `MoveIntent`, inserted by `attach` (`MW/mw_walkers_bevy/src/walkers.rs:657-751`), driven by `drive` (`:962`) and the corridor | No |
| Fighter (NPC or creature) | `ActionBody` + `ActionCharacter` + `Combatant` | Yes |
| Level dummy or sparring partner | Same action body, spawned with one (`MW/mw_player_bevy/src/dummy.rs:244`) | Yes |

- **The switch exists both ways, on the same entity.**
  - `promote` removes `Mover` and inserts the action set (`MW/mw_player_bevy/src/npc_fighters.rs:146-213`). It fires for a nearby drawn weapon or an `NpcEngage` with a target (`:163`).
  - `demote` waits `demote_s` in the idle move (`:228-255`). `attach` then rebuilds the walker with a **new** `NavCorridor` and `Walker`, so the goal is lost (`walkers.rs:738,745`).
- **`traversal.ron` covers every action body.** `ActionRules` is one global resource (`SF/sf_action_bevy/src/lib.rs:107`). The game loads the file at `MW/mw_player_bevy/src/lib.rs:287` and the slot clips at `:159-180`.
- **The probe is not player-only.** `step_actions` probes for any character pressing Jump or Up (`sf_action_bevy/src/lib.rs:387-391`).
- **Consequence:** nothing in the rule entries stops a promoted rat from mantling on the humanoid root track.
- **Unverified:** whether female and beast bodies' graphs hold the traversal clips.

## 2. Corridor and fighter steering

- `drive_corridors` queries `&Mover` only (`SF/sf_nav_bevy/src/corridor.rs:281`), so a promoted body has no corridor driver. `step_mover_corridor` needs only `loco.position` and `params`, so it can be generalised.
- With no goal, the corridor writes IDLE (`corridor.rs:342-350`).
- Drift over 0.75 m triggers a local repair (`SF/sf_nav/src/corridor.rs`, `step`, stage 3). A body crossing a link must therefore pause stepping, then resume with a repair or replan at `b`.
- **A fighter goes straight at its target.** `engage_fighters` steers to a point on the flat line to it (`SF/sf_ai_bevy/src/fighter.rs:116,204-213`). `fight` turns that into the stick (`SF/sf_combat_bevy/src/npc.rs:536-543,552`).
- **Target higher today:** the fighter pushes at the wall below. Distance is flat (`npc.rs:391-393`). `height_m` is filled (`:415`), but my grep of sf_combat, sf_combat_bevy and mw_player_bevy (tests excluded) found no reader. It may swing at someone overhead.
- **No path:** `reachable` is hardcoded `true` (`SF/sf_ai_bevy/src/combat.rs:394`), so `unreachable_mul` never applies.
- **A hostile walker** on `nav.failed` stands facing the target for `reposition_wait_s`, then retries (`MW/mw_walkers_bevy/src/reaction.rs:238-253`). A *partial* path sets neither `failed` nor `arrived` (`falls_short`, `corridor.rs:216-224`), so that branch misses it. This is the stand-and-stare case.

## 3. Starting a rule for a non-player

- Write `ActionCharacter.command` in `ActionSystems::Command`: `stick` toward the face (within 65°) plus one tick of `buttons.pressed`. `forward_and_jump` in `SF/sf_action_bevy/src/tests_mantle.rs:160` already does this.
- `fight` overwrites the whole command each tick for anyone with `NpcEngage` (`npc.rs:270-547`). Add a component that `fight` honours, or a set ordered after it. Don't rely on system order by luck.
- A refused Jump becomes a plain jump (`tests_mantle.rs:236`). `Up` may avoid that. **Unverified:** check `base.ron` for an `Up` rule.
- **Simplest honest mantle:** borrow an action body, align to the link, press, wait until `state.mov` is the traversal rule, wait for loco and grounded, check the feet are near `b`, then hand back.
- **Drop and jump have no traversal rule.** A drop is walking off with the stick, then falling and landing. A jump is the plain Jump.

## 4. Claims, and hits mid-link

- `Claims` is keyed by `SlotRef { placement, slot: u8 }` (`SF/sf_interaction/src/claims.rs:36`), and a user holds one slot (`door_pass.rs:26-29`). A nav link has no placement, so use a small table `NavLinkId -> ActorKey`. Copy the release-on-remove pattern (`door_pass.rs:473`).
- `link_cross.rs` is an unseen teleport between worldspaces. Don't reuse it.
- **Hit:** a forced reaction starts whatever the windows say (`SF/sf_action/src/step.rs`, "4-8. Candidates"; set at `SF/sf_combat/src/step.rs:817`). The warp output stops and the normal mover takes over from mid-air.
- The warp itself ignores collision (`place_warped`, `sf_action_bevy/src/lib.rs:509`), so the body may be inside the lip. A related case is tested: `sneak_pressed_during_a_mantle_does_not_leave_the_body_in_the_box` (`tests_mantle.rs:253`).
- **Knockdown:** `PhysicsHeld` freezes the capsule until the hand-back (`sf_action_bevy/src/lib.rs:175`).
- **Death:** `bury` removes the action set (`npc_fighters.rs:272`), so the claim must be released there too.

## 5. Classes and climb data

- `HUMANOID` and `LARGE` are Rust constants (`MW/mw_bake/src/nav.rs:87-123`). The runtime keeps only HUMANOID tiles (`MW/mw_walkers_bevy/src/nav.rs:59`).
- **Every ground creature gets HUMANOID** (`walkers.rs:744-747`). `ClassMask` on links therefore cannot separate a rat from a person. Use a per-actor `QueryFilter` by link kind and height.
- `TraverseKind` has no Mantle or Vault (`SF/sf_nav/src/types.rs:224`).
- **Envelope mismatch:**
  - The spec allows mantle to 1.5 h and climb to 2.5 h (nav.md "Links", `SF/sf_controller/src/context.rs:69-74`).
  - The rules play mantle only at 0.3-1.25 h and vault at 0.45-0.7 h (`traversal.ron`).
  - Cap generated links to the rule bands, or walkers will stall at links nobody can play.
- **Best home for the data:** a new record kind in `bevyrrowind/base/records/`, shaped like `temperaments.ron` (`define(kind, id: "class:guard" | "npc:...")`, individual wins over class). Add creature ids or skeletons, with a default for people and "none" for creatures. Resolve it in `attach`/`setup_of` (`walkers.rs:588`).

## 6. Test harnesses to reuse

- **Mantle with rules and physics shapes:** `tests_mantle.rs`: `course_boxes:51`, `run_on:187`, `vault_course:701`.
- **Promoted NPC:** `MW/mw_player_bevy/src/tests_npc.rs`:
  - `armed:54`
  - `a_steer_moves_a_promoted_npc_engaged_with_nobody:457`
  - `a_struck_npc_that_fights_back_engages_and_swings_at_the_player:478`
  - `a_struck_creature_fights_back…:570`
- **Walker on a navmesh:** `MW/mw_walkers_bevy/src/drive_tests.rs:71,164` and `combat_walk_tests.rs:20,40`.
- **Fighter glue:** `SF/sf_ai_bevy/src/fighter_tests.rs:35,62`.
- **Corridor:** `SF/sf_nav_bevy/src/corridor_tests.rs`.
- I found no single test that joins navmesh, action body and traversal rules. That harness is the first thing to build.

## 7. Recommended slices

| Slice | Biggest risk |
|---|---|
| 2a. Corridor stops at a link, emits "reached", pauses, resumes on done or failed | String-pulling and visibility shortcuts skip the link; drift repair fires mid-crossing |
| 2b. Link operator on an existing action body: align, press, verify, time out, claim | Probe or warp refuses from the link start; needs an approach distance |
| 2c. Walker borrows an action body and returns with goal and corridor kept | `promote` needs a compiled sheet and `Stats`; `demote` is slow and drops the goal. Add an explicit borrow marker and immediate hand-back |
| 2d. Hit, knockdown, death on a link | Body left inside the lip; snap to the nearest of `a`/`b` or the navmesh when not grounded |
| 4. Capability record and per-actor filter (**do before 3**) | HUMANOID for all creatures: a rat otherwise paths over mantles and stalls |
| 3a. Fighter follows the corridor to its target; straight line only at ring range on the same level | Path jitter fights the picker's standoff; replan on `chase_replan_m` |
| 3b. Real `reachable`, plus height in the picker | Query cost per target; cache at `retarget_s` |
| 3c. No path (failed **or** partial): back off out of range or behind cover | I did not look for an existing cover query; ship "out of range" first |

Mark the borrow so `NpcEngage`, tokens and hostility are not switched on for a peaceful climber.

## 8. Test levels

- Level tiles are built at load from static `collide` objects, HUMANOID only (`MW/mw_exterior_bevy/src/level/nav.rs:68,209-218`). `links()` returns empty (`:170`), so links appear there only if they are generated inside `nav.tiles`.
- `actors: [(id, spawn, ai: true)]` gives the game's own AI (`ai-lab.ron`). Without `ai` the level scripts them (`level/actors.rs:259`). Spawns named `sparring*` or `dummy*` make duelists (`level.rs:489`), which steer without nav.
- Actor ids are real Morrowind records, so they cannot run on this machine.
- **Nearest level:** `ledges.ron` for geometry (0.3-2.5 m boxes, 1-4 m gaps, no actors). Take actors and the panel kit from `sparring.ron` or `ai-lab.ron`. Make a new `climb-lab.ron` with tops at about 1.0, 2.0 and 3.0 m. The last is above the 2.25 m mantle limit, so it shows "goes around" via a ramp.
