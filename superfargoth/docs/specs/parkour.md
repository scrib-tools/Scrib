# Parkour moves: slide, long jump, roll, wall run, ledge hang, wall climb

Status: **PK0 to PK3 built 2026-12-25 with clips for slide, roll and wall run, off (`move.freerun.enabled`); nobody has seen them. Design 2026-12-17.** Owner, 2026-12-17: "It would be nice to also have the movements of mirror's edge etc",
together with the go for [first-person-eye.md](first-person-eye.md). Opens the part of ROADMAP 3.1b named here; beams, swings, haystack
leaps and climbing on hold grids stay parked. It extends [action.md](action.md) (FreeRun profile, B3 ledge catch and hang, B5 free-run),
it does not replace it. One simulation: every move works in first and third person, for a remote player, and later for NPCs.

## What the evidence says (public sources, read 2026-12-17)

- Mirror's Edge: momentum is "the fuel", few context-sensitive moves combined with the surroundings, no moves for their own sake
  ([interview](https://www.gamedeveloper.com/design/the-philosophy-of-faith-a-mirror-s-edge-interview)).
- Titanfall: wall run brings gravity in gradually; slopes must be told from walls; a small view tilt before the run lets the player
  expect it; a landing springs the view back by fall height; slide is crouch at a sprint with a small boost
  ([interview](https://www.gamedeveloper.com/design/designer-interview-getting-i-titanfall-i-s-controls-just-right)).
- Open worlds without marked surfaces scan the world live and delay or buffer the grab input (`../research/animation/07-industry-traversal-fp.md` §1).
- Code to learn from: `bevy_ahoy` (MIT/Apache-2.0, Bevy 0.20): coyote time, jump, mantle and tac buffers, `src/lib.rs:194-205`; Jeh3no's
  Godot controller (MIT): wall run by side rays, reduced gravity, a timer, exits on floor, lost wall, jump or released input.
- No public source gives the speeds, angles or times of Mirror's Edge: ours start as `Guess` and the owner tunes them.

## Industry comparison (2026-12-25)

What was opened in this run: code of [`bevy_ahoy`](https://raw.githubusercontent.com/janhohenheim/bevy_ahoy/main/src/lib.rs) (coyote 0.1 s, jump
buffer 0.15 s, wall jump with its own cooldown of 0.3 s, no slide, no wall run); a UE4
[wall run character](https://gist.github.com/braustin20/82376c9e908153ed833d0c07d4e0048e) (no licence: read, not copied); the readme of
[Foothold Core](https://raw.githubusercontent.com/gregorik/Foothold-Core/main/README.md) (MIT; its slide and wall run are only in the paid version).
The two makers' interviews above were read on 2026-12-17; their host is closed to the cloud, so they were **not** read again. Same for Epic's Mover tutorial on wall running.

| Question | Others | Ours |
|---|---|---|
| Gravity on a wall | Titanfall: comes in gradually; the UE4 code: a constant 0.65 | gradually, up to `gravity` of the record at the end of `time` |
| Falling onto a wall | the UE4 code: a push up when moving down | starts at `rise` at least |
| How a run ends | the UE4 code: no wall, or the button let go, no time limit | no wall, the stick let go, or the time |
| The same wall again | the UE4 code: at once | not before the ground or another wall: with a time limit it would be no limit |
| Slide | Titanfall: crouch at a sprint, a small boost | the same |

## Reuse check

Nothing to take over whole: `bevy_ahoy` is a complete controller of its own, without slide or wall run, and would replace our mover. The probes are ours already
(`sf_controller` `ContextQuery::WallBeside`, `Ceiling`). New is one field on a move rule, `drive`, with two kinds (`Glide`, `WallRun`), in `sf_action/src/drive.rs`.

## Owner

2026-12-17: "It would be nice to also have the movements of mirror's edge etc", and the two decisions at the end of this file. No page: his words fix which moves, his
row `parkour` fixes the keys (none new). The numbers are guesses for him to tune (decided by the agents, owner to confirm).

## Clips we have (names read from the two bundled packs, `bevyrrowind/assets/animation/quaternius/UAL{1,2}_RM.glb`)

| Move | Clips | Missing |
|---|---|---|
| Slide | UAL2 `Slide_Start`, `Slide_Loop`, `Slide_Exit` | - |
| Wall run, jump off it | UAL2 `WallRun_L_Loop`, `WallRun_R_Loop` (wired: L has the wall on the left, feet about 0.7 m to the side), `WallRun_Jump_L`, `WallRun_Jump_R` (not wired) | enter: blend |
| Long jump | UAL1 `Jump_Start`, `Jump_Loop`, `Jump_Land` | a running take-off |
| Roll landing | UAL1 `Roll` (in use) | - |
| Climb up from a ledge | UAL1 `ClimbLedge`, UAL2 `ClimbUp_1m`, `ClimbUp_2m` | - |
| Climb down, drop | UAL2 `GetOffWall_2m` | - |
| Hang, shimmy, run up a wall | UAL1 `Climb_Idle_Loop`, `Climb_Left_Loop`, `Climb_Right_Loop`, `Climb_Up_Loop`, hands by IK | made for a ladder or grid; **check that they look like hanging before building on them** |
| Turn and jump off a wall climb | - | a clip; not built without one |

## Design

1. **Speed is the resource.** Holding Sprint builds speed up; sharp turns, stops and bad landings cost it; a clean move keeps it. This is
   FE7's curve in the player's movement profile, with today's movement as the other preset. Moves ask for speed, they don't give it,
   except a small slide boost.
2. **Two intents, Up and Down** (they exist in action.md): Jump is Up, Crouch is Down. What they do follows from speed and surroundings:
   | | Up | Down |
   |---|---|---|
   | Sprinting, nothing ahead | long jump | slide |
   | Obstacle ahead | vault, mantle (built) | slide under, if it fits |
   | Wall ahead | run up it, catch the lip | - |
   | Wall beside, in the air or at a jump | wall run; Up again jumps off | let go |
   | Edge | jump | climb down to a hang |
   | Falling fast | catch a lip in reach | roll on landing |
3. **Surfaces are found, never marked.** The existing traversal probes gain a side pair (wall run) and a lip search ahead of a jump. A wall
   counts by slope, flatness over the next stretch, height and length; rocks and small huts mostly refuse, long walls take it.
4. **Forgiving timing:** coyote time, a buffered press, a small pull toward a lip or wall already in reach. All tunables. Never a move
   the player didn't press for, unless the FreeRun profile allows it (`auto_in`).
5. **Every move can be left:** each has an exit at any moment after its last contact; a refused move falls back to a plain jump.
6. **Data:** a move is a traversal rule record (conditions, probes, clip slots, speed kept, cancel windows), tunables for the numbers. One
   more move of a known kind needs a file. New Rust: the mover's wall-run and slide modes, the two probes.
7. **View:** only through the feel layers of first-person-eye.md 4 (tilt away from the wall, lower eye in a slide, landing dip), the head
   rig carries the rest. No look lock except while hanging.
8. **Server-safe:** fixed tick, input as commands, the camera is never read.

## Slices

| ID | Deliverable | Waits for |
|---|---|---|
| PK0 | **Built 2026-12-25** (`level-parkour`: beam, gaps of 3 to 5.5 m, a 4 m drop, a pit beside a wall). Not in it yet: short walls, slopes, lips at 2-4 m; speed and refused moves as text | - |
| PK1 | Speed build-up (FE7) and slide | PK0 |
| PK2 | Long jump, coyote time and buffer, roll on landing by speed and input | PK1 |
| PK3 | Wall run and jump off it | PK2 |
| PK4 | Ledge catch, hang, shimmy, climb up, climb down to a hang (action.md B3) | the hang clips seen |
| PK5 | Run up a wall to a lip | PK4 |

Each: headless tests that the same commands give the same ticks in both views, that a wrong surface refuses, and no body part through
the wall; then the owner's look. PK1-PK3 make one look together.

## Owner decisions (2026-12-17)

1. Everyone can do every move; skill (Athletics, Acrobatics in Morrowind) makes them longer, long runs and climbs cost fatigue.
2. Heavy armour allows the same moves, shorter and more tiring, by the load classes of [combat-load.md](combat-load.md) (one load, one
   set of tiers). **The heavy roll is a fat roll, on landing as in combat, with a thud the controller shakes to** (a rumble on the
   landing contact, through the path hits use: `combat-hit-feel.md` "Rumble"). No load forbids the roll (BG-169).
