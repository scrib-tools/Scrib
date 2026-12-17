# Co-op code audit, 2026-12-17

Read-only audit of the working tree against the 8 net-ready rules of `specs/net.md`. Nothing was compiled or run. Other
sessions had uncommitted edits (first person in `sf_action*`, `sf_controller*`, `mw_player_bevy`), so line numbers there
may shift. **[read]** = seen in code. **[infer]** = follows from what was read, not checked by a test.
Paths: `sf_*` under `superfargoth/crates/`, `mw_*` under `bevyrrowind/crates/`.
Size: S = a commit, M = a few commits, L = a lane needing design. Growth: **grows** = new code copies the pattern.

## Conclusion

- **The own character cannot be rewound and replayed today.** The parts below the ECS are right: a chooser that is a
  function of (state, command, sense), a mover that can step one character, fixed 60 Hz, integer clocks. The layer above
  is not: the tick is spread over batch systems that step *every* character, one tick's state is split over five
  components (none with serde), and stamina exists only inside the all-fighters combat step.
- **No hard blocker in the simulation's shape.** The work is extraction and plumbing (M), not a rewrite.
- **The largest engine gap is one active worldspace** (L, N5), as the spec says.
- **The gap that grows fastest is "the player" in the game crates**: about 60 direct uses of the host's id in non-test
  code of `mw_rpg_bevy` alone, on top of one `RpgState.pc`.
- Four cheap fixes stop growth or a data problem now: see "Cheap now".

## 1. The own-character tick

Order in `FixedUpdate` [read]: physics step, sample command (`sf_action_bevy/src/input.rs`, `sample`), water and stance
writers, lock, gate, `step_actions`, takeover, `move_bodies`, vitals refresh, combat step, stat sheet write-back.

| State | Where | Per entity | Serde | Note |
|---|---|---|---|---|
| `Command` (stick, view, buttons, lock, `face_view`, `turn_with_view`) | `sf_action/src/command.rs:160` | in `ActionCharacter` | yes | tick and `PlayerId` included |
| `InputSampler` | `command.rs:296` | `PlayerInput` | no | device side. Reads the last output's `buffering` and `steers`, so it must not run in a replay |
| `ActionState` | `sf_action/src/state.rs` | in `ActionCharacter` | **partly** | skipped: `warp`, `push`, `seat`, `seat_sensed`, `approach`, `buffer.early`, `body.swimming` |
| `ActionOutput` | `sf_action_bevy/src/lib.rs` (`ActionCharacter.output`) | yes | no | the mover, combat and the next sample read it |
| `focus`, `params` | same | yes | `params` yes | `params` are rewritten from tunables (`fp_eye.rs:72`, `swim.rs:350`) |
| `Locomotion` (with `MotionState`) | `sf_controller/src/mover.rs:378` | in `ActionBody` | **partly** | skipped: `inherited`, `squeeze`, `crush`, `current`, `water_floor`, `on_water`, `water_drag` |
| `GroundHit` (in `Locomotion`) | `sf_controller/src/probe.rs:69` | yes | **partly** | skipped: `body`, `velocity`, `angular_velocity`, `base_pose` (the moving base) |
| `ActionBody`: `root`, `frame_origin`, `correction` | `sf_action_bevy/src/lib.rs` | yes | no | `correction` and `frame_origin` are presentation |
| `ActionBody`: `prev`, `curr`, `warp_anchor`, `warp_progress` | same | yes, **private** | no | `warp_anchor` is gameplay: it places every tick of a mantle. The others are for drawing |
| Senses: `ActionGate`, `ActionLoad`, `LockAim`, `SoftAim`, `SeatAim`, `ActionAliases`, `PhysicsHandBack` | same | yes | no | written by other systems each tick. `PhysicsHandBack` is consumed by reading (`mem::take`) |
| `NoClip`, `AwaitingGround`, `PhysicsHeld` | same | yes | no | markers that change how the body steps |
| `Combatant.fighter`, `.fight` (pools, swing, hit-stop, `winded`, poise) | `sf_combat/src/fighter.rs:67,133` | yes | parts yes, `Combatant` no | `last` (feet before the step) is private |
| `LockOwner.timers` | `sf_combat_bevy/src/lock.rs` | yes | not derived | the lock target itself is in `ActionState` |
| `Stance` (sheathed, drawing, drawn) | `mw_player_bevy/src/combat.rs` | yes | no | withholds attacks; advanced in `advance_stance` |
| Stat sheet (health, fatigue) | `mw_player_bevy/src/vitals.rs:132,238` | on a *separate* character entity | saved | copied into the fighter, differences written back each tick |
| `ActionTick` | `sf_action_bevy/src/lib.rs:101` | **global** | - | advanced inside `sample` |
| `ActionRules`, `CombatData`, `ModernRules`, `CombatLoadTiers`, `LockConfig`, ground `G` | resources | global | - | constant inputs unless retuned. `ModernRules` also holds a per-character table |
| `Local<ContextProbes>`, `Local<KinematicMover>` | `step_actions`, `move_bodies` | global | - | scratch; the mover's fields are per-step buffers (`mover.rs:613`) |

Other dependencies [read]:

- **Frame rate:** none found in the chooser or mover. `dt` is the fixed step. The view angle is sampled into the command.
- **Iteration order:** combat sorts by `CharacterId` (`sf_combat_bevy/src/lib.rs`, `step`). Actor separation
  (`block_actors`) runs over all bodies in query order.
- **Bevy `Entity`:** not in `ActionState`, `Locomotion` or `FightState`. `LockOn(Entity)` is camera framing only.
- **First-person body turn:** inputs are in `Command`, limits in `CharacterParams`. `sf_controller::BodyTurn` is a different
  thing, the NPC mover's drawn turn. The facing choice is `sf_action/src/step.rs:1182-1200`: it reads the command, the
  sensed yaw and speed, and the params.

### Can one character run N ticks in one frame?

**No, as structured.** What prevents it, in order of work:

1. **Batch systems only.** `step_actions`, `move_bodies`, `gate`, `step` (combat), `update_locks` and `swim_bodies` query
   all characters. Running the schedule again would also step NPC fighters, physics and water. The pure calls exist
   (`sf_action::step`, `KinematicMover::step`, `mover.rs:632`), but the glue between them (sense building, `place_warped`,
   `clip_root`, launch, separation) is private to the plugin.
2. **Stamina is not separable.** Costs, regeneration and hit-stop clock rate are set in `sf_combat::step` over all units
   (`sf_combat/src/step.rs:303`). Jump and sprint cost stamina only while `hostile_near` (`:416`), which on a client
   depends on delayed NPCs.
3. **The snapshot is incomplete.** See the skipped fields above. A mid-mantle, seated, approaching or boat-riding
   character cannot be rebuilt from serde. A local in-memory rewind works (the types are `Clone`); a host correction does not.
4. **`reconcile` restores only `Locomotion`**, not `ActionState` or `warp_anchor`. It is called only by a test
   (`sf_action_bevy/src/tests.rs:189`). `CommandFeed` is used only inside `sf_action`.
5. **Some gameplay input is outside `Command`:** drawing a weapon reads device events in `Update`
   (`mw_player_bevy/src/combat.rs:763`). Use and secondary presses go through global latches (gap 2.4).
6. **Moving bases** read the live physics pose (`sf_physics_bevy/src/character.rs`, `refresh_base_motion`), so a replayed
   tick would ride the base's present motion.

No test replays a command stream through these systems. I searched by name only.

## 2. Gaps by slice

### N2: remote players visible

| # | Gap | Evidence | Size | Growth |
|---|---|---|---|---|
| 2.1 | **Every player has the same ids.** `PLAYER_CHARACTER = CharacterId(1)`, `HOST_KEY = PlayerKey(1)`. Two bodies collapse in combat's id map [infer] | `mw_player_bevy/src/lib.rs:150,530`; `mw_game_core/src/player.rs` | S for ids | grows |
| 2.2 | **A second `PlayerBody` fails silently.** `bodies.single()` falls back to the camera: scripts then see the camera as "player", doors measure from it | `mw_scripts_bevy/src/lib.rs:369`; `mw_doors_bevy/src/lib.rs:279` | S each | grows |
| 2.3 | **The camera owns the player's place.** The body spawns at the camera, doors move the camera (`traveler: cam`) and the body follows, the streaming anchor copies the camera | `mw_player_bevy/src/lib.rs:612,686,790`; `mw_doors_bevy` (`StartTravel`); `mw_exterior_bevy/src/exterior.rs:1448` | M | stable |
| 2.4 | **Player shell state is global:** `PlayerMode` (9 crates, with `body` and `last_ground` inside), `Focus`, `UsePresses`, `InteractButtons`, `RestoreBody`, `ArrivalSpot`. Fine for one *local* player, wrong wherever the host needs it for a guest | `mw_game_core/src/player.rs`; `mw_player_bevy/src/lib.rs:571-683,944-967` | M | grows |
| 2.5 | **The mod fingerprint hashes file size and modification time** (BG-101 confirmed). Two machines with identical files will not match, so every join would be refused | `sf_mods/src/load.rs:159-166` | S-M | stable |
| 2.6 | `PlayerBody` has no player id. The spec asks for `PlayerCharacter(PlayerId)` on the character | `mw_game_core/src/player.rs` | S | grows |

### N3: predicted movement

| # | Gap | Evidence | Size | Growth |
|---|---|---|---|---|
| 3.1 | No single-character tick function (section 1, item 1) | `sf_action_bevy/src/lib.rs` | M | grows: each new sense or per-tick writer adds a system |
| 3.2 | Fields skipped by serde, `ActionBody` and `ActionCharacter` without serde (item 3) | section 1 table | M | grows |
| 3.3 | Water mode, floor, current and drag are written by a system over all bodies, using one worldspace | `mw_environment_bevy/src/swim.rs:271` | S | stable |
| 3.4 | Fall guard, arrival and ground wait move the body in `Update`, outside the tick | `mw_player_bevy/src/lib.rs:686,727,824` | S-M | stable |

### N4: predicted actions, hits

| # | Gap | Evidence | Size | Growth |
|---|---|---|---|---|
| 4.1 | Own stamina inside the all-fighters step (item 2) | `sf_combat/src/step.rs:303-416` | M, small design | grows |
| 4.2 | **Weapon draw bypasses `Command`.** It also applies any player's press to every `PlayerBody` (the press query ignores its context) | `mw_player_bevy/src/combat.rs:763-780` | S | grows |
| 4.3 | **Combat messages carry `Entity`, no tick:** `HitLanded`, `CombatantDied`, `ItemUse`, `ItemUseCancelled`, `StaminaFlash`. The core `CombatEvent` uses `CharacterId`; the shell drops it | `sf_combat_bevy/src/lib.rs` | S-M | grows: crime, quests and sound read them |
| 4.4 | NPC fighter ids come from a counter at promotion, not the placement id. Fine on the host; clients need the mapping sent | `mw_player_bevy/src/npc_fighters.rs:73,158` | S | stable |
| 4.5 | `ImpactOnCharacter` has `Entity`, no tick (the archive's required change is **not built**) | `sf_physics_bevy/src/character.rs` | S | stable |

### N5: several regions on the host

| # | Gap | Evidence | Size | Growth |
|---|---|---|---|---|
| 5.1 | **One active worldspace.** Physics, ground probe, water, terrain heights and NPC systems follow it. Named in about 45 non-test files, 11 in `mw_walkers_bevy` | `sf_world_bevy/src/stream.rs:252`; `sf_physics_bevy/src/lib.rs:311-343` | L | grows |
| 5.2 | Physics holds one world per worldspace and steps only the active one. Two player groups far apart **in the same exterior** have no representation | `sf_physics/src/world.rs:989` | L | stable |
| 5.3 | Physics rebases around `anchors.iter().next()`: with several anchors, an arbitrary one | `sf_physics_bevy/src/lib.rs:325` | S | stable |
| 5.4 | Physics can drop steps (`max_steps_per_frame = 3`) while movers keep ticking, so the physics tick and action tick can diverge | `sf_physics_bevy/src/lib.rs:109,338` | S-M | stable |
| 5.5 | Carry: grab, drop and throw are `Entity` messages applied in `Update` | `sf_physics_bevy/src/carry.rs` | M | stable |
| 5.6 | Carried item's hand point takes the eye height from the first camera found | `mw_walkers_bevy/src/physics.rs` (`player_tick_view`) | S | stable |
| 5.7 | Script region is a single `ScriptRegion` | `mw_rpg_bevy/src/dialogue/local_scripts.rs:666` | M | stable |

### N6: scripts, dialogue, inventory, menus

| # | Gap | Evidence | Size | Growth |
|---|---|---|---|---|
| 6.1 | **One RPG character:** `RpgState.pc`. `Holder::Player(HOST)` maps to it, other players match nothing | `mw_rpg_bevy/src/dialogue.rs:200,1021`; `dialogue/services.rs:158,974,982`; `inventory.rs:457` | M-L | **grows fastest** |
| 6.2 | **Host id written directly** in gameplay: cast, item use, item drop, bash, bark distance, travel "hunted" test, script context. Several *refuse* other players | `cast.rs:69`, `item_use.rs:209`, `item_drop.rs:142`, `talk_requests.rs:46`, `dialogue/travel.rs:215`, `global_scripts.rs:365` | M | grows |
| 6.3 | **UI changes the world directly.** "Take all" and container moves edit `rpg.state` from the screen; trade calls `service_request` on `ResMut<Rpg>` in place | `mw_rpg_bevy/src/inventory_ui.rs:689-719`; `dialogue/trade_screen.rs:79-98` | M | grows: the inventory lane is active |
| 6.4 | **Any pausing screen stops the simulation** (`Time<Virtual>` paused, so no fixed ticks). Dialogue sets `PlayerMode.paused` | `mw_exterior_bevy/src/pause_menu.rs:357-363`; `dialogue.rs:1832` | S-M | stable |
| 6.5 | Focus ray runs from the camera in `Update` and returns nothing while paused. The host cannot re-check a guest's target with it | `mw_player_bevy/src/lib.rs:1064` | M | stable |
| 6.6 | The script player is one `Placed`, `PLAYER` one handle, and activations are filtered by `actor == PLAYER` | `mw_scripts_bevy/src/lib.rs:360`; `inventory.rs:278`; `dialogue.rs:1476` | M | grows |
| 6.7 | Crime: bounty, jail and arrest accept only the host | `mw_crime_bevy/src/arrest.rs:249,269`; `bounty.rs:97-152`; `jail.rs:149` | M | stable |
| 6.8 | Perception marks **every** `PlayerBody` as the host. Noise, head tracking, visibility and NPC directives name the host | `mw_walkers_bevy/src/sight.rs:90`, `noise_emitters.rs:333`, `head_track.rs:298`, `visibility.rs:94`, `directives.rs:145` | S-M | grows |

### N7: saves, clock

| # | Gap | Evidence | Size | Growth |
|---|---|---|---|---|
| 7.1 | **Every save stores the player under key 1**, on every machine. Two players' characters clash, and loading looks up that key | `mw_game_core/src/player.rs` (`HOST_KEY`, with a TODO); `mw_saves_bevy/src/lib.rs:467-491` | S now, M with a migration later | **grows with each save written** |
| 7.2 | Only one character is written and restored, though the format holds a list | same | M | stable |

### Randomness and clocks

No thread RNG or `rand` use found in the gameplay crates [read]. Two exceptions, both host-only, S, no slice blocked:

- `mw_walkers_bevy/src/activity.rs:925`: NPC activity draws are seeded by **Bevy entity bits and a frame counter**. They
  change with frame rate and spawn order. Rule 4 asks for (stable id, tick).
- `sf_rpg/src/barks/mod.rs:160`: the bark search can stop on a wall-clock deadline, so the chosen bark can differ.

Four tick counters exist: `ActionTick`, `StatTick`, `InteractionTick`, `AiExecTick`. The spec wants one. S-M, grows.

## 3. Cheap now

Each is a required change of the spec, not a new system. Ordered by what waiting costs:

1. A random profile `PlayerKey` (7.1), with key 1 accepted on load.
2. Weapon draw as a `Command` intent (4.2).
3. Stable id and tick on the combat messages (4.3).
4. A rule for new code: take the player from the request, event or body, never `PlayerId::HOST` (6.2, 6.8).

## 4. Already ready: do not rework

- **Chooser and mover on the fixed tick**, commands sampled per tick, drawing interpolated (`sf_action_bevy/src/lib.rs`).
- **`Command`**: serde, tick, `PlayerId`, yaw and pitch. `Command` is also where first person's facing flags live.
- **`CommandFeed`** (`command.rs:478`): ordering, duplicates, and the spec's 6-tick repeat rule. Not wired yet.
- **`reconcile` and the correction spring** exist for the drawn body.
- **Hits** come from baked socket tracks by move clock, not the drawn pose. Combat order is by stable id. `FightState` and
  `Fighter` are serde, and each (row, defender) lands once.
- **Keys** are hashes of content ids, the same on every machine (`sf_action/src/ids.rs`).
- **Activation** is request-shaped: `ActivateCommand { user, actor, target: PlacementId, verb, .. }`, then gates, then
  approval (`sf_interaction_bevy/src/activate.rs:158`). `PlayerFocus` is keyed by user. It lacks only a tick.
- **Stat and effect changes** are commands addressed to an owner; cast and eating rolls are seeded by tick.
- **Requests already carrying a `PlayerId`**: take, cast, item use, drop, replies, service events.
- **Player carry** already takes its view from the tick's command, not the camera (apart from 5.6).
- **Spawned objects** get ids from a counter kept in the save (`sf_world/src/overlay.rs:98,144`), as the spec assumes.
- **Streaming** accepts several anchors, each with a worldspace (`sf_world/src/scheduler.rs`).
- **Game clock** advances on the fixed clock (`sf_sky_bevy/src/lib.rs:659`).

## 5. Where the code contradicts the specs

- `net.md` "Replication model": "Gameplay components are already plain serde data, so a replication rule is a registration,
  not a rewrite." **Not true** for `ActionCharacter`, `ActionBody`, `Combatant`, `Stance`, nor for the skipped fields.
- `net.md` "Ownership": own stamina spend is predicted. The code ties it to all fighters and to nearby enemies. The
  correction test (position, move id, clock) would also not notice a stamina difference.
- `net.md` "Players": `PlayerCharacter(PlayerId)` on the character entity. The code has `PlayerCharacter { key }` on a
  separate, body-less entity, and an id-less `PlayerBody`.
- `net-history.md`, "Carry and throw" row: the per-frame camera view is outdated for the player (now per tick). The second
  half, host requests, still stands.
- Leads corrected: physics is **not** one world, it is one per worldspace with one stepping. The roughly 100 `HOST` uses
  in `mw_rpg_bevy` are about 60 outside tests, counting `HOST_KEY` and `PLAYER` too.

## 6. Not covered

- Most of `sf_action/src/step.rs` (the facing choice was read). Purity is judged from its signature and inputs.
- MWScript execution: `GetSecondsPassed` was found only in compiler tests and `MenuMode` not at all in the searched crates,
  but I did not trace how scripts are scheduled.
- Rest and wait, map markers, the travel core (`sf_travel*`), audio beyond the listener (on the camera, correct for a
  local player).
- NPC AI internals, seats, ragdolls, buoyancy, vehicles: only their player-facing edges.
- Weather overrides and the water clock. Level kits and dev tools were skipped on purpose.
- Costs: nothing measured, including the price of replaying several ticks in one frame.
