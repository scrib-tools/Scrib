# Swimming: dive, rise, breath, drowning, strokes, climbing out (ROADMAP 3.6)

Movement half of ROADMAP 3.6, built on FL-5 (surface swim + current, `water-bodies.md` FL-5). The underwater look is
`water-underwater.md`; floating bodies are `buoyancy.md`. Research input: `../research/swimming-2026-11-27.md` (SW-R;
history: read it only for a source). Ledger: `docs/ledger/water.md`. Rows SW-1..SW-13 below; each is one deliverable
and its test.

## Goal

The player (and every character on the same rules) swims at the surface by default, dives on purpose, drifts back up
when it lets go, swims slower than it runs, holds its breath under water and drowns when it runs out (Morrowind's
rule, `fHoldBreathTime`), plays the swim clips, and climbs out onto a dock or a quay as well as up a slope. Water
Breathing and Swift Swim (Morrowind effects 0 and 1) work. Modern first: the classic-rules version (OpenMW's
look-pitch steering at the surface, the Athletics speed formula, instant breath refill) is a later seam.

## Today (from code, 2026-11-27)

- **Since 2026-12-24 the swim and breath systems are `sf_swim_bevy`** (`SwimPlugin<W: SwimWater>`, `BreathPlugin<W>`, `SwimEffects`,
  `SheetElsewhere`, `Drowns`, `Drowning`); the game's `mw_environment_bevy/src/{swim,breath}.rs` only hand in its water, effects,
  sheets, who drowns and settings. Line numbers below are from before.
- Rule `sf_water/src/swim.rs` (`medium`, `:119`) and game systems `mw_environment_bevy/src/swim.rs` (`swim` `:100` for
  `Mover`s, `swim_bodies` `:122` for `ActionBody`s, the player's): `Ground` <-> `Swim { surface }`, `loco.current`.
  `surface` is the water height **above the feet** at the step's start (`sf_controller/src/mover.rs:224-228`).
- Mover: in `Swim` the vertical goal speed is the intent's Y (`mover.rs:690`); `finish_free` keeps the feet at most
  `surface - swim_depth` (`:1091-1096`; `swim_depth` 1.35 m default `:97`, `0.75 x height` from a rig `:128`) and
  lifts them over a floor within `step_up` (0.45 m, `:89`).
- Action layer: `Command` already carries `view: ViewDir { yaw, pitch }` (pitch up positive, `sf_action/src/command.rs:135-141`)
  and held bits for `Jump` and `Sneak` (`:160-176`); `intent()` builds `desired_velocity` from the 2D stick with
  **Y = 0** and the land gaits (`step.rs:1041-1061`); with no stick `rest()` gives zero (`:1066`, dispatch `:543-547`).
  Phases are `Grounded, Coyote, AirRising, AirFalling, Landed` (`rule.rs:202-208`), so a swimmer (never grounded)
  matches `air.fall` (`base_rules.ron:12-18`, states `[AirRising, AirFalling]`; the mover zeroes a swimmer's
  `vertical_speed`, `mover.rs:1110`, so it reads as `AirFalling`); `Jump` needs `Grounded`/`Coyote` (`base_rules.ron`
  `air.jump`), and a Jump press while neither goes to the **air jump buffer, not the latch** (`step.rs:409`), so
  no Jump-class rule can start from water today; `air.jump` ends only on `Touchdown` (`base_rules.ron:27`), which a
  body that jumps into water never gets; `Sneak` held sets `Mode::Sneak` (`step.rs:908-916`) and gait `Sneak`, and
  the input layer can make Sneak a toggle (`press = "toggle"`, `mw_player_bevy/src/tests.rs:318-323`).
- Warps: a Warp move places the body outside the mover (`sf_action_bevy/src/lib.rs:505-507`, `place_warped`
  `:440-467`) and the Sense counts a traversing body as grounded (`:341`); the mover's `Free::of` picks `Swim` before
  `Traversal` (`mover.rs:487-494`).
- Graph: parameter `swimming` and the swim states exist (`mw_graphs/src/build.rs:101`, `:239-249`, gate `:444-445`);
  the player's feed sets `on_ground`/`jumping` and never `swimming` (`mw_player_bevy/src/avatar.rs:316-321`).
- Stats/effects hooks: `sf_stats_bevy::StatCommand::new(owner, CauseKind, ops)` (`sf_stats_bevy/src/lib.rs:82-91`),
  `Stats { owner, .. }` (`:53-56`); `sf_effects_bevy::Effects { active, .. }` (`sf_effects_bevy/src/lib.rs:76-80`),
  summed magnitude `magnitude(&EffectKey, arg)` (`sf_effects/src/active.rs:207`); `WaterBreathing`, `SwiftSwim` are
  effects 0, 1 (`mw_effects/src/mgef.rs:71-72`).
- **Log spam diagnosed from code** (owner sitting 2026-11-26: 2273 `stops swimming`, 5 `starts`): in `swim_bodies` a
  swimmer whose surface moves (any wave) gets `next = Swim { new surface } != mode`, and the match's first arm
  `(MoverMode::Swim { .. }, _)` (`swim.rs:136`) logs "stops swimming" for Swim -> Swim. SW-1 fixes it.
- **A swimmer below its swim top never comes back up** (no restoring term with intent Y = 0); no dive input; swim speed
  = land speed; no climb-out from water (no swimming phase; `traverse.mantle.*` entries are `[Grounded, Coyote]`,
  `traversal_rules.ron:25,51`).

## Reuse check (rules 0-2)

- **Bevy 0.20:** no character controller and no swimming (wiki `bevy/`); ours is `sf_controller`.
- **Crates:** `bevy_tnua` (avian) and rapier's `KinematicCharacterController` have no swim mode (FL-5 reuse check,
  `water-bodies.md` "Reuse check"; U: not re-read for this spec). No crate implements breath or drowning rules.
- **Ours:** `WaterQuery::immersion` (`sf_water/src/query.rs:42`: `depth` = surface above the capsule's lowest point),
  the mover's `Swim` mode, the action layer's rules and traversal warps (`traverse.mantle.high`), `sf_stats` commands,
  `sf_effects` magnitudes, the tunables layers (`fSwimHeightScale` on the `Mod` layer, `swim.rs:39-52`). Everything
  here extends those; no new crate.

## Industry comparison

| Feature | Modern standard (source, status) | Morrowind / OpenMW @4337f4cd (R) | Ours |
|---|---|---|---|
| Depth control | surface by default, dive on purpose: GTA V dive at the surface, Cyberpunk hold swim-up / dive (E) | look pitch steers the 3D move, no dive key (`movementsolver.cpp:162-167`) | at the swim top the stick is flat; Sneak held dives, Jump held rises; under water the stick follows the view pitch (SW-5) |
| Idle under water | UE `Buoyancy` > 1 floats a character up (E); GTA/Cyberpunk drift up (E) | no rise (pitch only) | rise at `move.swim.rise_mps` to the swim top (SW-2) |
| Leaving into air | UE clamps at the surface; OpenMW "don't allow to swim up into the air" (`:206-215`) | same | existing top clamp (`mover.rs:1091`) |
| Breath | GTA ~15 s + damage after; Skyrim 10 s base, damage = share of health/s (UESP CK, E) | `fHoldBreathTime` 20 s, then `fSuffocationDamage` health/s; **instant refill**; knocked out in water = timer 0 (`actors.cpp:989-1051`) | timer from the GMST, flat damage from the GMST, refill over `swim.breath.refill_s` (modern; 0 = classic instant) (SW-7, SW-8) |
| Submerged | head under (UE volume test, E) | point at `1/fSwimHeightScale x height` above the feet under water (`worldimp.cpp:2130-2157`) | `immersion.depth >= swim.breath.submerged_fraction x height`, adapter sets `1/fSwimHeightScale` |
| Swim speed | own speed, slower than land: UE `MaxSwimSpeed` (E); RDR2/GTA slower strokes (E) | `run x (fSwimRunBase 0.5 + Athletics term) x (1 + 0.01 SwiftSwim)` (`actor.hpp:28-34`) | land gait x `move.swim.speed_scale` 0.5 (the `fSwimRunBase` share) x Swift Swim (SW-3, SW-12); Athletics term = classic seam |
| In-water restrictions | no jump, no crouch (all refs, E) | `inwater` zeroes jump, drops sneak (`character.cpp:2007-2012, 2201-2203`) | jump refused (not grounded), sneak gait off in water, Sneak = dive (SW-4) |
| Exit | slopes everywhere; ledges: UE `JumpOutOfWater` pop (E), GTA/RDR2 climb-out clip (U) | slopes only | slopes (built) + climb-out = the high mantle started from water (SW-10) |
| Breath UI | bar while under water and not full (GTA, Cyberpunk, Skyrim; E) | breath meter (vanilla HUD) | HUD bar shown only while not full (SW-9) |
| Stamina in water | splits: BotW/RDR2 drain (exhaustion sinks), Skyrim/GTA mostly free (E) | fatigue drain while swimming (`character.cpp:2161-2194`) | plain stroke free (regenerates), sprint stroke drains by the land sprint rule, exhaustion ends only the sprint (owner Q2 2026-11-29; SW-13) |

## Model

### Vertical motion (SW-2, `sf_controller`, every swimmer)

In `Swim { surface }` the swim top is `top = surface - swim_depth` (metres above the feet; > 0: the feet are below it).
The vertical goal speed becomes:

- `intent.desired_velocity.y` when `|y| > 1e-3` (the swimmer asks: dive or rise);
- else, below the top (`top > 0`): `min(swim_rise, top / dt)`, so the rise stops exactly at the top in one tick
  instead of overshooting into the clamp; at or above the top: 0 (today's clamp keeps the feet at the top as waves move).

`MoverParams::swim_rise` (m/s) defaults to `move.swim.rise_mps`. Movers with `Fly` are untouched. The bottom still stops
a diver (the floor lift). One rule for players and NPCs: an idle NPC swimmer floats up too (OpenMW's NPC `AiBreathe`
becomes mostly unneeded; NPC lane hook).

### Swim speed (SW-3, `sf_controller`)

In `Swim` the whole goal velocity (3D, before the current is added, FL-5b) is scaled by `MoverParams::swim_speed_scale`
(default `move.swim.speed_scale`); the SW-2 idle rise is buoyancy, not a stroke, and keeps its own speed. The land gait still picks the stroke (walk = slow stroke, run, sprint = fast stroke),
so animation and AI keep their gaits; a host writes a per-body scale for effects (Swift Swim, SW-12) and later the
classic Athletics formula.

### Steering and the dive (SW-4, SW-5, `sf_action`)

- `Sense::swim: Option<SwimSense>`, `SwimSense { below_top: f32 }` (metres the feet are under the swim top, >= 0), filled
  by `sf_action_bevy` from `body.loco.mode` (`Swim { surface }` -> `below_top = (surface - swim_depth).max(0.0)`),
  **none while `loco.traversing`** (a warp owns the body; it already senses as grounded, `lib.rs:341`).
- `Phase::Swimming` (true while `swim` is some); `AirRising`/`AirFalling` and `Coyote` are false while swimming, so
  `air.fall` and `air.jump` never start in water. New base rule `loco.swim` (`kind: Locomotion`, `category:
  Locomotion`, `states: [Swimming]`, slots `["loco.move"]`: the graph picks the swim clips from its `swimming`
  parameter, SW-6). `air.fall` lapses on its own when swimming starts (automatic, its entry fails, `step.rs:466`);
  `air.jump` is class-started and ends only on `Touchdown`, so **`ExitOn::Touchdown` also fires the tick swimming
  starts** (a water landing is a touchdown; `Landed` stays false, so no landing band plays).
- A Jump press while swimming is **latched like a grounded one** (the air jump buffer, `step.rs:409`, is for
  `!grounded && !coyote && !swimming`), so Jump-class rules with `Swimming` in their states can start (SW-10).
- While swimming `update_mode` never gives `Mode::Sneak` (Sneak held is the dive key); sprint stays (the fast stroke).
- A sneak **toggle** (input layer) is cleared when the player starts swimming (`mw_player_bevy`, SW-5b), so a
  toggled sneak never dives on its own; in water the key then acts as a held dive key, and the toggle starts fresh on
  land.
- `intent()` in water: the stick's direction as on land; when `below_top > move.swim.pitch_below_m` the stick's
  forward axis is rotated by `command.view.pitch` (look down + forward = deeper), at the top it stays flat (modern: no
  accidental dive at the surface; the classic seam is pitch steering everywhere). Then a vertical term
  `(jump_held - sneak_held) x move.swim.vertical_ratio x run forward speed` is added, **also with no stick** (the
  dispatch at `step.rs:543-547` gives `rest()` today: the swimming branch replaces it). Both keys held: 0. The mover
  then applies the swim scale (SW-3).
- Bindings unchanged: Jump (Space / pad South) and Sneak (Left Ctrl / left stick click) are the free camera's up and
  down keys already (`mw_controls_bevy/src/lib.rs:371-398`). Net-ready: no `Command` change.
- Cost: a held Jump runs the context probe every tick (`sf_action_bevy/src/lib.rs:333-338` probes on press or hold),
  so a rising swimmer pays one `ObstacleAhead` probe per tick, as a held Jump on land does today; accepted.

### Breath and drowning (SW-7 rule, SW-8 system)

Pure rule `sf_water::breath` (Bevy-free, beside `swim`):

```rust
pub struct BreathParams { pub hold_s: f32, pub refill_s: f32, pub damage_per_s: f32, pub submerged_fraction: f32 }
pub struct Breath { pub left_s: f32 }                          // full = hold_s
pub struct BreathInput { pub submerged: bool, pub water_breathing: bool, pub knocked_out_in_water: bool }
pub fn submerged(immersion: &Immersion, height: f32, p: &BreathParams) -> bool  // depth >= fraction x height
pub fn step(b: &mut Breath, input: BreathInput, p: &BreathParams, dt: f32) -> f32 // health damage this tick
```

- Submerged without water breathing: `left_s` counts down, clamped at 0; **the tick it reaches 0** the step returns
  `damage_per_s x dt`, and every tick after (OpenMW `actors.cpp:1022-1036`: `timeLeft` clamped, damage when it is 0).
- Knocked out with the **feet** under the surface (`immersion.depth > 0`, not the submerged test: OpenMW's
  `isUnderwater(position)` at `actors.cpp:1011-1013`) and no water breathing: `left_s = 0` and damage the same tick.
  Water breathing: no countdown (the timer refills). Gate as OpenMW: the summed magnitude `> 0`
  (`actors.cpp:1015`, `== 0` drowns); our effects roll the record's min/max as OpenMW's `roll` does
  (`spelleffects.cpp:47-54, 1355`), so a no-magnitude effect reads what its record stores, the same field OpenMW reads.
- Not submerged (or breathing water): `left_s` rises by `hold_s / refill_s x dt` (`refill_s = 0`: full at once, the
  classic rule). No damage.
- `hold_s` changed live (a mod layer): `left_s` is clamped to it.

*The sample (`sf_sample/src/pool.rs`) is the second game on it:* its health is `Combatant`'s, so it reads `Drowning` itself.

*As built since 2026-12-24:* the system is `sf_swim_bevy/src/breath.rs`. Who drowns is the host's marker `Drowns` on the body or a
child; harm is a message `Drowning { body, damage }`, which `harm` turns into the `StatCommand` below for a body with a sheet, and which a
game without sheets reads itself. A marked body holds a `Breath` with or without a sheet. One marked `Sinks` never swims (`sf_water::swim::sunk`:
a wader at any depth), so one that stands under water drowns there instead of floating up. The rest as designed:

Game system (`FixedUpdate`, after `swim`/`swim_bodies`): every non-flying
`ActionBody` or `Mover` with `Stats` **that is the player or an NPC** gets a `Breath` component the first tick it is
submerged (removed when full and dry, so the query stays small). **Creatures never drown** (OpenMW calls
`updateDrowning` only for `isNpc()` actors, `actors.cpp:1663-1667`; the player is an NPC there); SW-8 tells them apart
by the reference's record kind (NPC_ vs CREA) as the actor spawn already knows it (the builder names the component it
reads). Immersion from the same capsule as `swim.rs` (`capsule`, `:64`); water breathing = `Effects` summed magnitude
of effect 0 (`WaterBreathing`) > 0; damage sent as one `StatCommand::new(stats.owner, CauseKind::Rules,
vec![StatOp::PoolAdjust { pool: health, delta: -damage, below_zero: false, above_max: false }])` per tick with damage
(OpenMW `health.setCurrent(current - d)`, `actors.cpp:1035-1037`, clamps at 0 the same way; `health` = the table's
index of the game's health pool). The adapter puts `fHoldBreathTime` -> `swim.breath.hold_s`, `fSuffocationDamage` ->
`swim.breath.damage_per_s`, `1 / fSwimHeightScale` -> `swim.breath.submerged_fraction` on the `Mod` layer (the pattern
of `swim.rs:49-52`). God mode (OpenMW exempts the player, `:1028`): the dev god toggle, if any, gates the damage;
none built today. NPC `AiBreathe` (stacked under half breath, `:1003-1008`) is the NPC lane's hook; SW-2's idle rise
covers most of it. Drown sound and the player's hit overlay: later rows (audio, HUD).

### Climbing out (SW-10)

A traversal rule `traverse.swim.climb_out` in `traversal_rules.ron`, the high mantle's entry and owner with the
swimming state: `kind: Traversal`, `category: Traversal`, `rank: 195`, slot `traverse.mantle.high` (Morrowind has no
climb-out clip; a dedicated clip is an animation-lane follow-up), `owner: Warp(target: LedgeTop(inset: 0.4), profile:
Linear, refuse_ratio: 0.5, steer: false, stand: Some(1.17))`, entry `classes: [Jump, Up]`, `need_forward: true`,
`modes: [Normal, FreeRun]`, `states: [Swimming]`, `speed: Some((0.0, 12.0))`, probe `Obstacle(classes: [Mantle],
height: (0.72, 1.25))` (built 0.72: SW-10 As built), `exits: [(on: End, to: Loco)]`, `steer: false`, `redo_ticks: 12`. Band in capsule heights from
the feet: a swimmer at its top has its feet `0.75 h` under the surface, so the lip runs from level with the water to
`0.5 h` (0.9 m for a 1.8 m capsule) above it; above `1.25 h` the clip's 2.14 m rise at `stand` would be stretched (the
high mantle stops there too), and the probe classes faces over `1.5 h` as `Climb` anyway (`context.rs:485-488`).
Warp correction at the band's low end, estimated from the high mantle's numbers (root 2.14 m up and 1.8 m on at
`stand`, capsule at the face ~0.7 m from the lip): `|(0.7 - 1.8, 1.35 - 2.14)| / 2.8 ~ 0.48`, under `refuse_ratio`
0.5; SW-10's test prints the measured ratio at both ends (a refusal there narrows the band, not the ratio).
The context probe already runs on a Jump press (`sf_action_bevy/src/lib.rs:333-338`) and the press is latched in water
(SW-4). **`swim_bodies` does not skip traversing bodies:** the mover is skipped during a warp (`lib.rs:505-507`), so the
mode is unused while it plays, and the water rule switches the body to `Ground` on its own as the warp lifts it out
(below `swim.exit_fraction`); a mode frozen at `Swim` would instead run the first post-warp mover step as `Free::Swim`
(it wins over `Traversal`, `mover.rs:487-494`) against a stale surface. The same holds in reverse: a vault that drops
into the sea ends in `Swim`.

### Animation hook (SW-6)

`avatar.rs` sets `gp::SWIMMING` from `matches!(body.loco.mode, MoverMode::Swim { .. })` beside `on_ground`. The graph's
swim states are the animation lane's; attitude (swim pitch from the view, `loco.attitude`, `mover.rs:298-302`) is a
later animation slice.

## Classic seam (not built)

Pitch steering also at the surface (OpenMW), the Athletics term of the speed formula (per-body `swim_speed_scale`),
instant refill (`swim.breath.refill_s = 0`), fatigue drain (SW-13's rule with OpenMW's GMSTs). All are values or one
per-body scale, so the classic preset sets them; no classic code now.

## Net-ready

Fixed tick (`FixedUpdate`), input as commands (no `Command` change: view pitch and held bits already in it), breath and
damage host-authoritative (`Net::Gameplay` tunables; `StatCommand` is the host path), the breath bar and swim clips are
presentation fed from host state, a remote player is just another `ActionBody`.

## Tunables

| Key | Crate | Unit | Range | Default | Source |
|---|---|---|---|---|---|
| `move.swim.rise_mps` | sf_controller | None (m/s) | 0..3 | 0.8 | Guess (UE `Buoyancy` > 1 floats up, E) |
| `move.swim.speed_scale` | sf_controller | Ratio | 0.1..1.5 | 0.5 | Reference (OpenMW `fSwimRunBase` 0.5, `actor.hpp:28-34`) |
| `move.swim.vertical_ratio` | sf_action | Ratio | 0..1.5 | 0.6 | Guess (share of the run forward speed, before the swim scale) |
| `move.swim.pitch_below_m` | sf_action | Meters | 0..3 | 0.3 | Guess (below the top by this, the view pitch steers) |
| `swim.breath.hold_s` | sf_water | Seconds | 1..600 | 20 | Reference (`fHoldBreathTime`; the adapter sets it from the record) |
| `swim.breath.refill_s` | sf_water | Seconds | 0..30 | 2 | Guess (modern refills over a moment, GTA/Skyrim E; 0 = OpenMW instant) |
| `swim.breath.damage_per_s` | sf_water | None (health/s) | 0..100 | 3 | Reference (OpenMW `actors.cpp:1032` comment; the adapter sets `fSuffocationDamage`) |
| `swim.breath.submerged_fraction` | sf_water | Ratio | 0.5..1.5 | 1.1 | Reference (OpenMW `1/fSwimHeightScale`, `worldimp.cpp:2130-2157`) |

All `Scope::Dev`, `Net::Gameplay`, `Lifetime::Live`, like the FL-5c `swim.*` keys. `MoverParams` fields default from
their `Def` (the `CRUSH_DEPTH_M` pattern, `mover.rs:35`, `:99`).

## Build rows

Verify per CONTRIBUTING "During a slice"; tunables census after each.

- **SW-1** log on real changes only, `mw_environment_bevy/src/swim.rs`: a pure `transition(from, to) -> Option<bool>`
  (`Some(true)` starts, `Some(false)` stops, `None` for Swim -> Swim and the rest) used by `swim_bodies`. Test
  (`swim_tests.rs`): `Swim{1.0} -> Swim{1.1}` None, `Ground -> Swim` Some(true), `Swim -> Ground` Some(false),
  `Ground -> Ground` None.
  - *As built (2026-11-27):* `transition` in `swim.rs` compares only "is Swim" on both sides; `swim_bodies` logs by
    its result, so a wave moving a swimmer's surface no longer logs "stops swimming". Test
    `swim_log_fires_on_real_changes_only` (the four cases above). `swim` (movers) never logged and is unchanged.
- **SW-2** surface return, `sf_controller/src/mover.rs` (+ `tests.rs`): `MoverParams::swim_rise`, `move.swim.rise_mps`.
  Test `idle_swimmers_rise_to_the_top`: a swimmer 2 m under its top (flat water, no floor near) with zero intent
  reaches the top within `2 / 0.8 + 1` s and then stays within 1 cm of it for 2 s, never above it; with intent Y -1 it
  sinks to the bed (the existing `swimmers_stop_at_the_surface_and_the_bottom` stays green).
  - *As built (2026-11-27):* `SWIM_RISE_MPS` (`move.swim.rise_mps`, 0.8 m/s Guess, `Live`) in `mover.rs`, re-exported;
    `begin` sets the Swim goal Y to the intent's Y when `|y| > 1e-3`, else `min(swim_rise, top / dt)` below the top, else
    0; the clamp in `finish_free` is unchanged. Test `idle_swimmers_rise_to_the_top` (feet 2 m under, bed 8 m below:
    reaches the top within 3.5 s, holds within 1 cm for 2 s, never above; intent Y -1 sinks to the bed).
- **SW-3** swim speed, `mover.rs` (+ tests): `MoverParams::swim_speed_scale`, `move.swim.speed_scale`. Test: a run
  intent of 4 m/s in `Swim` settles at 2.0 +- 0.05 m/s; the same intent in `Ground` at 4.0 (unchanged); current still
  added unscaled (1 m/s current + zero intent = 1 m/s of feet displacement: the current goes into the step's
  displacement, `mover.rs:742-743`, not into `motion.velocity`). The existing
  `swimmers_stop_at_the_surface_and_the_bottom` (`tests.rs:1084`) asserts `z > 2.0` after 6 s at 0.5 m/s forward:
  with the scale it travels 1.5 m, so that test sets `swim_speed_scale: 1.0` (it tests the clamps, not the speed).
  - *As built (2026-11-27):* `SWIM_SPEED_SCALE` (`move.swim.speed_scale`, 0.5 Ratio, Reference OpenMW `fSwimRunBase`,
    `Live`) in `mover.rs`, re-exported; `begin` scales the Swim goal's X, Z and the asked Y; the SW-2 idle rise and the
    current stay unscaled (buoyancy and drift, not strokes). Test `swim_speed_is_a_share_of_the_land_gait` (run 4 m/s:
    swim 2.0, ground 4.0, 1 m/s current idle = 1 m/s); the clamp test and `intent_adds_to_the_current` set the scale
    to 1.0, `idle_swimmers_rise_to_the_top` gives the dive 25 s for its 10 m.
- **SW-4** swimming phase, `sf_action` (`step.rs` `Sense`/`Facts`/`body_edges`/the Jump latch at `:409`, `rule.rs`
  `Phase`, `ExitOn::Touchdown` at `step.rs:460`, `base_rules.ron` `loco.swim`) + `sf_action_bevy/src/lib.rs` (fill
  `Sense::swim`, none while traversing). Tests (sf_action step tests): a swimming sense runs `loco.swim`, never
  `air.fall`; a body in `air.jump` whose sense turns swimming ends `air.jump` that tick and runs `loco.swim` (no
  landing band); a Jump press while swimming is latched (not in `timers.jump_pressed`) and starts no `air.jump`; a
  body that walks off a ledge straight into water has no `Coyote` (no jump); Sneak held gives a gait other than
  `Sneak`; an action-body app test: a body in `Swim` gets `Sense::swim` with `below_top` = `surface - swim_depth`, and
  none while `traversing`.
  - *As built (2026-11-27):* `Sense::swim: Option<SwimSense { below_top }>` (re-exported), `Phase::Swimming`,
    `BodyMemory::swimming` (`serde(default)`); `body_edges` also returns the water-entry edge, which fires
    `ExitOn::Touchdown`, and water clears `launched`/`left_ground` like ground (no coyote). Base rule `loco.swim` (7th,
    after `air.fall`). `sf_action_bevy` `swim_sense` (`below_top` clamped at 0). Tests: five in `sf_action` `tests.rs`
    (a standing jump into a pit's water: with the stick held, the stand-in harness leaves `air.jump` on its press tick,
    before any water; not investigated, logged in the water ledger) +
    `a_swimming_body_senses_its_depth_and_runs_the_swim_rule`.
- **SW-5** dive and pitch steering, `sf_action/src/step.rs` `intent()` + tunables. Tests: at the top, Sneak held and no
  stick -> `y < 0`, horizontal 0; at the top, view pitch -45 deg + forward stick -> `y == 0`; 1 m under the top, same
  input -> `y / horizontal = -1 +- 1e-3`; Jump + Sneak held -> `y == 0`; on land nothing changes (existing tests).
  - *As built (2026-11-27):* `SWIM_VERTICAL_RATIO` (`move.swim.vertical_ratio` 0.6) and `SWIM_PITCH_BELOW_M`
    (`move.swim.pitch_below_m` 0.3 m), both Guess, `Live`, in `sf_action/src/state.rs` as `CharacterParams` fields,
    re-exported. `step.rs` `swim_intent` replaces the dispatch while `Sense::swim` is some and the rule steers: the land
    intent (or `rest`), its part along the view yaw pitched by the view below the threshold, plus the Jump/Sneak term x
    the run gait's forward speed. Tests (`tests.rs`): the four above + `on_land_the_swim_keys_and_the_pitch_do_nothing`.
  - *As built (2026-11-29, TUN-W):* until then the two defs were declared but bound nowhere (`--set move.swim.*` did
    nothing). Now `mw_environment_bevy/src/swim.rs` binds them into `SwimStrokeSettings` and `swim_stroke` (before
    `ActionSystems::Step`) writes them into every `ActionCharacter`'s params when they differ; catalogued as
    `sf_action::swim`. Test `the_stroke_tunables_reach_every_character_live`.
- **SW-5b** sneak toggle off in water, `mw_player_bevy` (the toggle's owner; `tests.rs:318` harness): the player's
  sneak toggle clears on the tick its body starts swimming. Test: toggle on, body enters `Swim` -> the command's Sneak
  bit is up the next tick; a Ctrl press in water holds it only while held (dive), and on land the toggle works as
  before.
  - *As built (2026-11-27):* `mw_player_bevy/src/swim_keys.rs` `swim_sneak_hold` (Update, after `rebind`): while the
    body is in `MoverMode::Swim` the sneak action's `bevy_enhanced_input` `Toggle` condition is removed (the toggle
    clears, the key then fires while held) and a `ParkedToggle` marker set; on land it returns once the action is not
    `Fired`, so climbing out with Ctrl down never toggles sneak on. Hold mode has no condition and is untouched. Test
    `sneak_toggle_clears_in_water_and_holds_there` (`tests.rs`).
- **SW-6** graph hook, `mw_player_bevy/src/avatar.rs` (+ `tests_avatar.rs`): `swimming` set from the mode. Test: the
  player's graph reads `swimming == true` the tick its body is in `Swim`, false back on `Ground`.
  - *As built (2026-11-27):* `avatar.rs` `feed` sets `gp::SWIMMING` from `matches!(loco.mode, MoverMode::Swim { .. })`
    beside `on_ground`, every frame. Test `the_graph_swims_with_the_body` (`tests_avatar.rs`; its test graph gained the
    `swimming` param): dry on land, true the tick after the mode is set to `Swim`, false the tick after `Ground`.
- **SW-7** breath rule, `sf_water/src/breath.rs` + `breath_tests.rs` + `lib.rs` mod/TUNABLES. Exact tests: hold 20 s at
  `dt = 1/64` s (binary-exact, so tick counts are exact in f32): no damage for 1279 ticks, tick 1280 (where `left_s`
  reaches 0) returns `3 / 64`, every later tick too; refill 2 s from 0: full after 128 ticks, half after 64; refill 0:
  full in one tick; water breathing submerged: no countdown, no damage; knocked out with the feet in water (not
  submerged): `left_s` 0 and `3 / 64` that tick; `submerged`: depth 2.0 of a 1.8 m capsule at 1.1 -> true, 1.95 ->
  false (clear of the f32 edge at 1.98); `hold_s` lowered below `left_s` clamps.
  - *As built (2026-11-27):* `sf_water/src/breath.rs` (`BreathParams`, `Breath { left_s }` with `full`/`is_full`,
    `BreathInput`, `submerged`, `step`; four `swim.breath.*` Defs in `breath::TUNABLES` and the crate's `TUNABLES`).
    `step` order: water breathing refills and never damages (even knocked out), else knocked out in water empties at
    once with damage, else submerged counts down and damages from the tick it is 0, else refills. 8 tests in
    `breath_tests.rs`. Not wired yet (SW-8 registers the keys in the game's table).
- **SW-8** breath system, `mw_environment_bevy/src/breath.rs` (+ `lib`/`water::add` wiring, manifest: `sf_stats_bevy`,
  `sf_effects_bevy`, `mw_effects` if not reachable already; `deny`, `hakari`, `bevy_variants`). Test (headless, the
  float/swim test water): an action body with `Stats` (health 100) held 3 m under a lake loses `3 x (t - 20)` health
  (+- one tick) by `t = 25 s`, none before 20 s; with a running Water Breathing effect none; a creature body held the
  same way gets no `Breath` and loses nothing; lifted out it refills and its `Breath` is removed when full; the GMSTs
  land on the `Mod` layer when the records have them.
  - *As built (2026-11-27):* `mw_environment_bevy/src/breath.rs` `breathe` (`FixedUpdate`, after `swim`/`swim_bodies`,
    before `StatSystems::Apply`: damage lands the same tick); `Breath(sf_water::Breath)` component; drowns = player body
    (sheet on `PlayerCharacter` `HOST_KEY`) or an `NPC_` `Character` on the body or a child (sheet there); `BreathSettings`
    carries `WaterBreathing`'s key (`mw_effects::effect_key`). Knocked out is always false (no knockout state yet). GMSTs
    read in `WaterInputs::build`. Deps: `sf_stats_bevy`, `sf_effects_bevy`, `mw_effects`, `mw_actors` (all in the app
    graph; Bevy variants one group). 5 tests in `breath_tests.rs` at 64 Hz (85 +- 3/64 health at 25 s). **Gap:** the
    game's effect table has no `WaterBreathing` def (`mw_effects/src/mgef.rs` `archetype` covers slice A1 only), so a
    Water Breathing spell never runs in game yet; the test casts a stand-in `MagnitudeStat` def under the same key.
    *Gap closed (EF-W, 2026-11-28):* `mw_effects` maps MGEF 0 and 1 to `MagnitudeStat` on `waterbreathing` /
    `swiftswim` (`mw_stats::MAGNITUDE_STATS`, after the AI settings); `breath_tests.rs` and `swift_swim_tests.rs` now
    run the game's own effect table (`MwEffects::from_records`), so potions and spells reach both systems.
- **SW-9** breath bar, `mw_player_bevy/src/hud.rs` (+ test): shown iff the player's `Breath.left_s < hold_s`, fill =
  share left. Test: hidden dry, shown at 50 % with fill 0.5, hidden again when full. Look: owner check in SW-11.
  - *As built (2026-11-27):* the `Breath` component moved to `mw_game_core/src/breath.rs` (`{ left_s, hold_s }`,
    `share`, `is_short`; `mw_environment_bevy::breath` re-exports it and writes `hold_s` from `BreathParams`), since
    `mw_player_bevy` sees neither `mw_environment_bevy` nor `sf_water`. `hud.rs` `breath_value` adds bar `breath` after
    the vitals in whole percent (the HUD resyncs per percent, as the vitals per point); label `hud-bar-breath`. No theme
    colour yet (default fill; look in SW-11). Test `the_breath_bar_shows_only_while_short_of_breath`.
- **SW-10** climb out, `sf_action/src/traversal_rules.ron` (after SW-4's latch). Test (`sf_action_bevy` headless
  traversal harness, water from a test `Swim` driver like `swim_bodies`): a swimmer at its top at a quay whose top is
  0.5 m above the water presses Jump facing it -> `traverse.swim.climb_out` starts, the feet end on the top and the
  body is in `Ground` the tick after the warp ends; a quay at the water level also climbs; a quay 1.5 m above the water
  starts nothing (probe class `Climb`); prints the warp correction ratio at both band ends (measurement, not a limit).
  - *As built (2026-11-28):* rule `traverse.swim.climb_out` as above, but the band's low end is **0.72 h** (a lip
    ~5 cm under the waterline): at 0.75 h a waterline lip sat on the inclusive band edge and passed or failed on f32
    rounding. Test `a_swimmer_climbs_out_onto_a_low_quay_and_not_up_a_high_one` (`sf_action_bevy/src/tests_mantle.rs`,
    a `sea` system standing in for `swim_bodies` at 0.7/0.6): measured ratio 0.40 (quay 0.5 m), 0.48 (waterline),
    0.49 (0.72 h end), 0.38 (1.25 h end), all under 0.5; feet end on the top 0.4 m past the lip, mode `Ground`.
- **SW-11** owner check WA-18 (`visual-checks/terrain-water.md` + index line, QUESTIONS.md): after SW-1..SW-10, a
  Seyda Neen sea scene: dive (Ctrl), rise (Space), let go (floats up), swim clips, breath bar, drown, climb onto the
  dock. Reachability first (CONTRIBUTING loop rule): a headless test over the real cell (records present, else skip)
  that the water query swims the player at the scene's water point and the context probe finds a `Mantle` obstacle in
  the climb-out band at the dock; the entry names that test.
  - *As built, SW-11a (2026-11-28):* two ignored real-install tests. `mw_exterior_bevy/src/swim_reach_tests.rs`
    `seyda_neen_docks_are_swimmable_and_climbable`: the 9 cells about Seyda Neen with the game's `collision.cook`
    shapes, real `LAND` heights, the sea at 0, the swim rule on `fSwimHeightScale` 0.9 (start a swim on the bed, stay
    afloat at the float depth) and the `ObstacleAhead` probe in 16 headings around the 12 `ex_de_docks_*` placements:
    ~53 climb-out-band `Mantle`s; best lip +0.42 m over the sea at `ex_de_docks_center`, feet (-126.8, -1.35, 1051.8),
    heading (0.92, -0.38) (WA-18's camera). `mw_effects/tests/real_install.rs` `swimming_potions_reach_their_magnitude_stats`:
    `p_water_breathing_s`, `p_swift_swim_b/c/e/q` map onto the `waterbreathing` / `swiftswim` stats.
  - *As built, SW-11b (2026-11-28):* scene `wa-seyda-swim` (`bevyrrowind/scenes.ron`: SW-11a's camera, noon, clear;
    F11 drops the player in at the eye) and check WA-18 (`visual-checks/terrain-water.md`, 4 yes/no). The breath bar's
    colour: `.sf-hud-bar.breath` teal `rgb(60, 190, 190)` in the Morrowind theme sheet, OpenMW's drowning track
    (`files/data/mygui/openmw_progress.skin.xml`, commit 37080728; vanilla has no ini colour for it).
- **SW-12** Swift Swim, `mw_environment_bevy/src/swim.rs`: per body `swim_speed_scale = move.swim.speed_scale x (1 +
  0.01 x SwiftSwim magnitude)` (OpenMW `actor.hpp:28-34`), written only on change. Test: magnitude 50 -> 1.5 x the
  base scale; effect gone -> base.
  - *As built (2026-11-28):* `swim.rs` `swift_swim` (`FixedUpdate`, before `ControllerSystems::Step` and
    `ActionSystems::Move`) on every awake `Mover` and every `ActionBody`; the sheet's `Effects` found as `breath` finds
    them (player: `PlayerCharacter` `HOST_KEY`; else the body or a child), creatures included (OpenMW applies it to any
    actor). `SwimSpeedSettings { base, swift_swim }`: `move.swim.speed_scale` is now registered and bound live here
    (`swim::SPEED_TUNABLES`, catalog line); factor clamped at 0. Tests `swift_swim_tests.rs` (real effects pipeline,
    stand-in `MagnitudeStat` def under the game's key): 50 -> 1.5 x base, ended -> base; the base follows its tunable.
- **SW-13** stamina in water (owner Q2 2026-11-29: "like walking, otherwise you drown; sprinting does cost stamina"):
  plain strokes free, the sprint stroke costs stamina by the land sprint's rule, exhaustion ends the sprint stroke and
  never drowns. **As built:** no new code: Sprint held + stick is `Mode::FreeRun` in water too (`update_mode`,
  `sf_action/src/step.rs:924`), so `sf_combat` `vitals` (`step.rs:243-262`) drains it near a hostile and the winded gate
  refuses it back to the plain stroke; breath never reads stamina. Locked by `sf_combat/tests/combat.rs`
  `swim_sprint_costs_by_the_land_rule_and_exhaustion_only_ends_it` (harness actors gain a `Sense::swim`).

## Water Walking

**Research (WW-R, 2026-11-29; no code yet).** Morrowind's `WaterWalking` effect (MGEF `0x11C8`,
`mw_effects/src/mgef.rs:73`) is in the record table, but nothing reads it.

- **Morrowind (UESP `Morrowind:Water_Walking`, R).** Alteration, spells, built-in potions and scrolls; you walk or run on
  water at your normal speed "as if it were solid ground", so you can't dive while it runs; cast or drunk deep under
  water it fails with "You cannot cast this effect at the moment". Odd vanilla bugs (delayed fall damage, forcing
  under through a sloping cave ceiling): not ported.
- **OpenMW @ `4337f4cd` (R, raw files from github.com/OpenMW/openmw).**
  - *The floor:* every cell with water has one static Bullet plane at the cell's water height, collision group `Water`
    (`mwphysics/physicssystem.cpp:824-842` `updateWater`). An actor collides with it only while its WaterWalking
    magnitude is > 0 and its collision is on (`:657-665` → `mwphysics/actor.cpp:147-155` `getCollisionMask` adds
    `CollisionType_Water`, `:304-311`). The normal ground test then stands it on the plane and sets
    `mWalkingOnWater` (`mwphysics/movementsolver.cpp:381-397`). The plane is flat: no waves.
  - *Start under water:* each physics frame, an actor with the effect whose feet are under the level is moved straight
    up to the surface if an upward trace to `level + half height` is clear (`mwphysics/mtphysics.cpp:176-182`,
    `actor.cpp:325-334` `canMoveToWaterSurface`). The effect is refused before it applies (message `sMagicInvalidEffect`)
    when the point `(fSwimHeightScale + 1) x height` above the feet is still under water, i.e. water deeper than about
    1.9 heights, or when the feet are under and the way up is blocked (`mwworld/worldimp.cpp:2171-2189`
    `isWaterWalkingCastableOnTarget`, checked in `mwmechanics/spelleffects.cpp:976-987` `shouldRemoveEffect`). A pure
    water creature that is swimming drops it at once (`:978`).
  - *End on water:* the mask loses `Water` on the next frame, the actor falls in and the swim rules take over (no
    special case).
  - *Drowning:* knocked out while walking on water counts as under water: breath to 0 at once
    (`mwmechanics/actors.cpp:1011-1018`).
  - *AI:* with the effect an actor's path may cross water (`Flag_swim`), costed at its walk speed, not its swim
    speed (`mwmechanics/aipackage.cpp:456-466, 494-501`).
- **Industry.** Skyrim (UESP `Skyrim:Waterwalking`, R) behaves the same way, and an effect starting under water
  "instantly transports you to the surface". No reference game walks on waves: Bethesda's water is flat per cell. With
  waves, our standard is the buoyancy one: the CPU wave twin's height at the point (`WaterQuery`, `buoyancy.md`), the
  same height the swim surface already uses.
- **What we have.** One shared ground probe for every character (`sf_controller/src/probe.rs:128` `GroundProbe`,
  composed by `Nearest`; the game's is `mw_walkers_bevy/src/walkers.rs:146-160` terrain + statics), so a collider or
  probe that only some characters hit does not fit as is. Per character the mover already takes a host-refreshed
  height: `MoverMode::Swim { surface }` (`mover.rs:255-259`), fed by `swim.rs` from `water.world.immersion`
  (`swim.rs:174-179`), and the host already turns an effect magnitude into mover params (Swift Swim:
  `swim.rs:269-290` over `BodyEffects::magnitude`). Bevy: nothing (no character controller); crates: Avian has
  collision layers per collider, but our mover is our own (`physics.md`), so a layer is not the mechanism.
- **Conclusion for the spec.** A per-character floor in the mover: the host gives a Ground-mode character with the effect
  the water surface height under its feet each step (the wave twin, or the pool's flat level); the mover treats it as one
  more walkable ground hit (nearest of the probe and this floor), as OpenMW's plane but following the waves. Start
  under water: lift to the surface when the way up is clear, refuse the effect past `(swim_height_scale + 1) x height`
  (Morrowind's rule, the adapter's). End: drop the floor; the swim switch does the rest. The framework never names
  the effect: the host passes "walks on water" per body. Out of scope here: NPC paths over water (the NPC lane, from
  OpenMW's walk-speed cost), the "can't cast" message (the magic lane's message, from the refusal).

### The rule (WW-S, 2026-11-29)

**Framework, `sf_controller` (WW-1).** `Locomotion::water_floor: Option<WaterFloor>`, `#[serde(skip)]`: runtime only,
the host writes it every tick before the step like `current` (`mover.rs:362-367`), so the save shape does not change
(a load stands on the bottom or falls for one tick, then the host refreshes it). `WaterFloor { height: f64 (world Y,
`WaterSample::height`'s type), normal: Vec3, surface: SurfaceId }`. The mover never names an effect: a body has a
floor or not.

- *One more ground hit.* A helper `with_floor(query, hit, floor) -> Option<GroundHit>` builds the floor's hit for a
  downward ground cast: `distance = origin.y - radius - height` (the sphere's centre stops `radius` above a flat plane;
  the same formula with radius 0 for a ray, so `rise` = `height - feet.y`, `mover.rs:1186-1188`), kept when
  `0 <= distance <= max`; the nearer of it and the probe's hit wins (higher ground, a bank or a jetty, stands it on
  that). The hit is `GroundHit::new(point, n, distance, surface)` with no body: no ride (`ride_base` needs a body,
  `mover.rs:443-444`); the cast re-reads the height every step. Applied to the two downward ground casts of a
  `Ground` step: stage 2 (`mover.rs:590-600`, only when `p.free` is `None`) and the deflected re-cast (`:1030`). Not
  `step_over` (`:1172-1184`): it runs only when stage 2's hit was unwalkable, so a floor above that hit already won,
  and it keeps only ground at least as high as the steep bit, which a floor below it never is. Never the wall sweeps
  (stage 1, `carry`): the floor is a plane under the feet, not a wall. Not the free casts either (`Swim` gets only the
  explicit lift below, which sweeps for a ceiling; a merged hit in `finish_free` would set `dy = g` after the ceiling
  sweep, `mover.rs:1146-1157`, and push a swimmer through it).
- *Waves.* `n` is the sample's normal when it is walkable for this mover (`GroundHit::walkable`, `probe.rs`), else
  `Vec3::Y`: a steep crest never makes the body slide (OpenMW's plane is flat; a slide off a wave would be a bug, not
  a rule). The standing-still skip of the ground cast (`ground_query`, `mover.rs:975`) does not apply while a floor
  is set: the surface moves under a still body. The feet follow the floor exactly every step (`feet + up`,
  `mover.rs:1054`); only the drawn root smooths a change over 0.02 m in one step, with the existing step smoothing
  (`height_offset`, `mover.rs:1047-1053`): no new spring.
- *Lift (start under water).* With a floor above the feet beyond the cast (`height - feet.y > step_up` in `Ground`,
  any amount in `Swim`), the mover sweeps the capsule up by that much (`params.sweep(feet, Y x dy)` + `probe_one`, as
  `rise_ballistic` does, `mover.rs:943`); clear: the feet go to the floor in that step, `vertical_speed` 0, `grounded`
  the floor's hit (OpenMW moves the actor straight up in one frame, `mtphysics.cpp:176-182`); blocked: nothing changes
  (a swimmer keeps swimming and the lift is tried again next step, as OpenMW's each frame). The mover still never
  writes `mode`: a lifted swimmer has its feet at the surface, so the host's swim rule (exit fraction, `swim.rs:146-152`)
  switches it to `Ground` on the next tick.
- *Modes.* `Fly` ignores the floor (levitation wins). `Swim` uses it only for the lift.

**Framework, `sf_water::swim` (WW-1).** `pub fn walk_floor(immersion: &Immersion, height: f32, params: &SwimParams)
-> Option<(f64, Vec3)>`: the floor's height and normal from the sample at the capsule's axis (`Immersion::sample`,
`query.rs:42-49`; present over water at the feet's XZ even when the capsule is above it, `depth` then negative,
`query.rs:72-97`, so a fall lands on it); `None` without water there, or when the water over the feet (`immersion.depth`) is deeper than
`(params.enter_fraction + 1) x height` (OpenMW's refusal depth, `worldimp.cpp:2171-2189`, with `enter_fraction` =
`fSwimHeightScale` on our Mod layer, `swim.rs:120-123`). OpenMW refuses the effect at cast time; we gate the floor per
tick instead: a diver too deep keeps swimming and is lifted once it rises within the limit. The effect's removal and
the "You cannot cast this effect" message are the magic lane's (Later).

**Adapter, `mw_environment_bevy/src/swim.rs` (WW-2).** The `WaterWalking` effect key (`mw_effects`, as `SwiftSwim`,
`swim.rs:87-93`): a body with the effect running (on its sheet: the player's on
`PlayerCharacter`, anyone else's on the body or a child) and that is not flying gets `water_floor` from `walk_floor`
over the immersion `medium_of` already computes; "running" means a running `WaterWalking` entry on the sheet, not a
magnitude > 0 (a no-magnitude effect, EF-WW) (`swim.rs:174-180`; one water query per body, as today), surface
`SurfaceId::DEFAULT` until footsteps know water; every other body gets `None`, a flying one included (`medium_of`
returns `None` for `Fly` and the systems `continue`, `swim.rs:175-177, 192, 214`: the floor is cleared before that, so a
levitating body keeps no stale floor). A `Ground` body with a floor whose feet are at most `step_up` under it
(standing on it, or within the cast) is not switched to `Swim` by `next_mode`: a crest passing through the capsule
must not make it swim. A deeper one (its lift blocked by a ceiling) follows the swim rule as today, so it swims and the
`Swim` lift retries; without that test a blocked wader would walk the bottom of deep water in `Ground` mode. Written
only when it changes. The current stays the swim rule's: a body on the surface has `fraction` ~0, so the wade current
(`wade_gain x fraction`, `sf_water/src/swim.rs:134-137`, line 136) is ~0 and a river does not carry it (OpenMW's plane has no
current either). Both systems: `swim` (movers, NPCs) and `swim_bodies` (action bodies, the player). End:
the magnitude reaches 0, the floor goes, the body falls in and the swim rule takes over (no special case, as OpenMW).

**Tunables:** none new. The refusal depth reuses `swim.enter_fraction`; the lift is instant (OpenMW's); walkability
is the mover's slope limit; the smoothing is the existing step smoothing. **Perf:** one helper per ground cast for
bodies with a floor, no new water query: no perf row. **Save:** `#[serde(skip)]` runtime field; WW-1 runs
`test -p sf_save_bevy` anyway.

**Tests (WW-1, `sf_controller/src/tests/water_floor.rs`, a `mod` of `tests.rs`):** `a_floor_holds_a_walker_on_the_surface`
(bottom 5 m under a floor at 0, walk 2 s: feet at 0 ± 1e-4, grounded every step); `a_still_body_follows_a_moving_floor`
(floor height `0.1 sin t`, intent zero: feet track it within 1e-4, i.e. the skip is off); `a_fall_lands_on_the_floor`
(from 3 m: grounded, `vertical_speed` 0, feet at the floor); `higher_ground_beats_the_floor` (a bank 0.2 m above the
floor: stands on the bank); `a_steep_wave_is_still_walkable` (floor normal 60° off up: grounded, `slide` zero);
`a_swimmer_is_lifted_when_clear` (Swim, feet 3 m under: one step puts them on the floor); `a_blocked_lift_stays_under`
(a ceiling 1 m above a swimmer's head: feet stay under the ceiling); `a_wader_is_lifted_from_the_bottom` (Ground on
the bottom 1 m under the floor: lifted); `no_floor_drops_into_the_water` (floor removed: falls). `sf_water`
(`swim_tests`): `walk_floor_within_the_limit`, `walk_floor_none_too_deep`, `walk_floor_none_without_water`.
**WW-2 (`mw_environment_bevy/src/water_walk_tests.rs`):** app tests over a flat pool: `water_walking_keeps_a_walker_on_the_surface`
(a body with the effect stays `Ground` at the surface for 120 ticks), `water_walking_lifts_a_swimmer` (a body
swimming 2 m under gets the effect: `Ground` at the surface within 3 ticks), `water_walking_ends_in_the_water` (the
effect removed: `Swim` within 60 ticks); and over the real record db (ignored like the other real-content tests, needs
the game data): `water_walking_is_reachable` (the record db has at least one spell, potion or enchantment carrying
`WaterWalking`, found by effect rather than by an ID (vanilla IDs not checked here: U), and applying that effect sets
the floor). Plus `a_blocked_wader_swims` (a floored `Ground` body 2 m under a ceiling: `Swim` next tick).
**Derives:** `WaterFloor` is `Clone, Copy, Debug, PartialEq` (as `Locomotion`); `Locomotion::new` sets `None`.

**Review (WW-V, 2026-11-29).** Checked against code and OpenMW @ `4337f4cd` (`worldimp.cpp:2146-2189` read: the depth
limit is `isUnderwater(target, mSwimHeightScale + 1)`, the point `(scale + 1) x 2 x half height` above the feet;
`mtphysics.cpp:176-182` read: the lift runs every frame at any depth while the feet are under and the way up is clear).
Fixed: a floored `Ground` body deeper than `step_up` now follows the swim rule (else a blocked wader walks the bottom);
the floor merges only into `Ground` casts (`step_over` dropped as unreachable, free casts would push through a ceiling);
the feet follow the floor exactly, only the drawn root smooths; the host clears the floor before the `Fly` skip; the
real-content test finds the effect by record, not by a guessed ID; derives and constructor named.

**As built (WW-1, 2026-11-29).** `sf_controller` `WaterFloor` + `Locomotion::water_floor` (`mover.rs`: `WaterFloor::hit`,
`with_floor` in stage 2 for `Ground` steps and the deflected re-cast, `lift_to_floor` at the top of `finish` beyond
`step_up` and at the end of `finish_free` for `Swim`); one addition to the spec: `Locomotion::on_water` (`serde(skip)`, the
mover sets it when the grounded hit is the floor's), because a body standing still on the floor skipped its cast and
hung in the air once the floor went. `sf_water::swim::walk_floor`. Tests: 10 in `tests/water_floor.rs` (+ the floor is
not saved), 3 in `swim_tests.rs`.

**As built (EF-WW, 2026-11-29, found in WW-2).** `WaterWalking` had no def in the game's effect table, so a cast did
nothing: it is now a magnitude stat as Water Breathing and Swift Swim (EF-W; `mw_stats` `waterwalking` at 146,
`mw_effects` archetype 2). It is a no-magnitude effect, so WW-2 reads "a running `WaterWalking` effect", not "magnitude
> 0" (OpenMW takes the record's magnitude; our sources keep it, the install's `p_water_walking_s` carries 1, but the
rule must not hang on it). Real-content proof: `mw_effects` `swimming_potions_reach_their_magnitude_stats` (ignored,
real install) finds `p_water_walking_s`.

**As built (WW-2, 2026-11-29).** `mw_environment_bevy/src/swim.rs`: `WaterWalkEffect` (the key), `BodyEffects::running`
(a `Running` entry of the key on the sheet, any magnitude), `water_of` (medium, floor, `held` = `Ground` with a floor and
`immersion.depth <= step_up`), `next_mode(.., held)`; both systems write `water_floor` only on change and clear it before
the `Fly` skip. `sf_controller_bevy` re-exports `WaterFloor`, `SurfaceId`. Tests: 4 app tests in `water_walk_tests.rs`
(the blocked wader under a fixed slab, `refresh_queries` since no physics plugin steps), and the ignored
`water_walking_is_reachable`: on the install, `p_water_walking_s` (magnitude 1, 15 s) sets the floor.

**Build rows:** WW-1 (`sf_controller` mover.rs + probe-free helper, `tests/water_floor.rs`; `sf_water/src/swim.rs`
+ `swim_tests.rs`), WW-2 (`mw_environment_bevy/src/swim.rs` + `water_walk_tests.rs`), WW-3 the owner check.

## Wading

### Research (WD-R, 2026-11-29; docs only)

**Asked.** How shipped games slow a character walking into water by depth (speed curve, sprint, animation), what
OpenMW does, what Bevy and the crates offer, and what our mover has, so WD-S can write the rule.

**Today (from code).** No wading slowdown. A `Ground` body keeps its intent's full horizontal speed at any depth until
the swim rule flips it to `Swim` at `enter_fraction` of its height under water (`sf_water/src/swim.rs:116-145`,
default 0.7; the game sets 0.9 from `fSwimHeightScale`, `mw_environment_bevy/src/swim.rs:144-146`); from then strokes
move at `swim_speed_scale` 0.5 of the intent (`sf_controller/src/mover.rs:804-816`, SW-3). So the player runs in at
full speed to 1.62 m of water and then halves at once: the stutter WD-2 asks about. What the host already has each
tick: `Immersion { depth, fraction }` and `Medium::surface` (`swim.rs` `water_of`, `mw_environment_bevy/src/swim.rs:213`),
and the per-tick, unsaved `Locomotion` fields the host writes (`current`, `water_floor`, both `#[serde(skip)]`,
`mover.rs:429-437`): the pattern a wading factor would follow (no save change). The current already scales by depth
for waders (`wade_gain x fraction`, `swim.rs:135-137`).

**OpenMW (Morrowind behaviour).** No depth term: `Npc::getMaxSpeed` picks levitate, else swim
(`world->isSwimming`), else run, else walk, then encumbrance and werewolf multipliers
(`apps/openmw/mwclass/npc.cpp:874-912` at `f889575702b500f4244d66b18b988ee9c3df40f8`); the only wading-specific
behaviour is the water footstep sound once the feet are under (`npc.cpp:1147-1150`). Vanilla = factor 1 until the
swim entry: the classic seam's value.

**Our references (RDR2, KCD2, Cyberpunk 2077, GTA V).** No published rule found (U for all four). Searches returned
only swimming facts: RDR2's Arthur swims slowly on stamina (GameSpot, Shacknews); KCD2's Henry cannot swim, and players
report he slows in mud (Steam discussions, not a documented rule); nothing for Cyberpunk or GTA V wading. Footage
impressions are not sources and are not used.

**Engines and other shipped games.**
- Unreal Mover (`SwimmingSettings` / `FSwimmingControlSettings`, `WaterMovementUtils.h`): the swim velocity is scaled
  by `WaterVelocityMinMultiplier` at the depth where a pawn goes from wading to swimming, rising to full at
  `WaterVelocityDepthForMax` (Epic API docs, read through search summaries only: U). The industry point it makes:
  speed is continuous at the wade-to-swim boundary, the swim side starts slow and speeds up with depth.
- Valheim (wiki "Movement speed"): running in water at least 0.4 m deep reduces the speed toward walking speed by a
  formula (page refused automated reads, 403: formula U).
- Fallout 4 mod (Nexus 108154): resistance grows gradually with depth, shallow water barely slows, and speed is
  floored above zero so a body never stalls (summary only: U).
- Unreal forum practice ("Walking In Shallow Water physics Volume"): compare the water top with the root height, set a
  speed multiplier the movement and the anim blueprint both read.

**Real data.** PLoS ONE, "Prediction of ground reaction forces while walking in water" (PMC6638929; adults 1.71 m mean
height), self-selected velocity by water depth: 0.75 m 0.73 m/s, 0.90 m 0.66, 1.05 m 0.62, 1.20 m 0.52, 1.35 m 0.47.
As a share of height: 0.44 h 0.73, 0.53 h 0.66, 0.61 h 0.62, 0.70 h 0.52, 0.79 h 0.47 m/s. Against a typical
comfortable land walk of ~1.4 m/s (U: the land figure is not from this paper; Bohannon 1997 is the usual source, not
read here) that is roughly 0.52 at hip depth down to 0.34 at chest depth. Knee depth: the energy-optimal walking
speed falls from 1.02 m/s dry to 0.32 m/s (CORE 478536347, nine men; an economy optimum, not a top speed: U for the
rest of the paper). Drag is 0.5 rho Cd A v^2 with water ~830 times denser than air, and the immersed frontal area grows
with depth: the slowdown is real from the knee up and steep past the hips.

**Bevy and crates.** Bevy 0.20 has no character controller and no water. The controller crates we know (bevy_tnua,
Avian's and Rapier's kinematic controllers) have no water medium or wading rule (U: not re-read this pass); our mover
is our own (`sf_controller`), so the rule lives there or in its host.

**What WD-S has to decide (from the above).**
1. The factor as a curve over the immersed share of height (`Immersion::fraction`, not metres: creatures differ in
   size), multiplying the intent's horizontal speed in `Ground` mode: 1 when dry, barely below 1 at the ankles, falling
   from the knees, a floor above zero (no stall).
2. Continuity at the swim entry: the curve ends at (or near) `swim_speed_scale` at `enter_fraction`, so wading turns
   into swimming without a speed jump (UE Mover's min multiplier at the wading depth makes the same point).
3. Feel against realism: the measured curve (0.52 at hip, 0.34 at chest) is harsher than game practice (Valheim: run
   toward walk); Elden-Ring-like feel argues for the gentler end; values `Guess` within a range, tuned live.
4. Sprint and run: the same factor on every gait (the simplest reading of Valheim's run-toward-walk), or a cap.
5. Swift Swim applies only while swimming (OpenMW `getSwimSpeed`); Water Walking on the surface (`on_water`) wades at 1.
6. Everyone: the mover's host writes it for the player and NPCs alike; animation follows the slower speed (the gait
   graph reads speed); no saved field (`#[serde(skip)]`, as `current`).
7. Classic seam: vanilla = factor 1 (OpenMW), a later classic-rules switch.

### The rule (WD-S, 2026-11-29)

**Rule (framework, every character).** A walking body in water moves at `wade_factor(f)` of its intent's horizontal
speed, `f` = the immersed share of its height (`Immersion::fraction`, so a rat and a giant wade alike):

```
t = clamp((f - start) / (enter_fraction - start), 0, 1)
wade_factor(f) = 1 - (1 - min_factor) * smoothstep(t)        // smoothstep(t) = t^2 (3 - 2 t)
```

1 when dry and at the ankles (`f <= start`), easing from the shins, `min_factor` at the swim entry (`f >=
enter_fraction`), never below it (the Fallout 4 mod's floor, research above: no stall). Smoothstep is flat at both
ends, so the slowdown starts softly and meets the swim entry without a kink. Choices and sources:
- **A share of height, not metres:** creatures of every size (research decision 1).
- **`min_factor` default 0.5 = `move.swim.speed_scale`'s default:** a wader at the swim entry moves as fast as a
  swimmer with the same intent, so wading turns into swimming with no speed jump (UE Mover's min multiplier at the
  wading depth, research). Gentler than the measured curve (0.52 at hip, 0.34 at chest, PLoS ONE PMC6638929) for an
  Elden-Ring-like feel: at the default the hip (0.5 h, enter 0.9) gives 0.75 and the knee (0.28 h) 0.93. `Guess`,
  tuned live. If someone tunes `move.swim.speed_scale`, they tune this alongside it (the help text says so); no hidden
  coupling between the two crates.
- **Every gait:** the same factor on walk, run and sprint (the intent is scaled, not a gait cap; Valheim's run-toward-walk
  is the same direction). Sneak too.
- **Swift Swim:** unchanged, swimming only (OpenMW `getSwimSpeed`); wading has no magic term.
- **Swimmers, flyers, traversals and water walkers:** no factor. A swimmer has its own `swim_speed_scale`; `Fly` bodies
  are skipped by the host (`water_of`); a traversal (vault, ladder) keeps its own speed; a water walker stands on the
  surface (`Immersion::depth` ~0, so `f` ~0 and the factor is 1) and the mover also skips the factor when
  `Locomotion::on_water` (a guard, not a second rule).
- **Hysteresis:** a swimmer stops swimming at `exit_fraction` 0.6 and then wades at `wade_factor(0.6)` (0.66 at the
  defaults, game enter 0.9): a step up in speed as it walks out, never a stall.

**Where it lives.**
- `sf_water::swim` (Bevy-free): `WadeParams { start, min_factor }` inside `SwimParams` (the two new tunables), `pub fn
  wade_factor(fraction, &SwimParams) -> f32` (a non-finite fraction gives 1: guard it, `f32::clamp` passes NaN
  through; `enter_fraction <= start` after tuning gives a step, 1 below `enter_fraction` and `min_factor` from it, no
  division), and `Medium::drag: f32` = `1 - wade_factor` for a wader, 0 when dry or swimming (`medium()`,
  `sf_water/src/swim.rs:116-145`; `Medium::DRY` gets `drag: 0.0`, its two early returns use it).
- `sf_controller::Locomotion::water_drag: f32`, the share of the intent's horizontal speed the water takes (0 = dry),
  `#[serde(skip)]` like `current` (`mover.rs:429-437`): the host writes it every tick and a loaded character reads 0
  (full speed) until then, never a stall; the save shape is unchanged. A drag rather than a factor so the skipped
  field's default (0.0) is the dry value.
- The mover (`mover.rs:776`, after `loco.motion.goals`): when `free.is_none()` (walking: grounded or airborne in
  `Ground` mode) and not `loco.on_water`, `v_goal.x *= 1 - water_drag; v_goal.z *= 1 - water_drag` (clamped to 0..=1).
  The action rules read the body's planar velocity (`sf_action_bevy/src/lib.rs:330-345`, `step_params` and
  `Sense::planar_speed`), so the walk/run animation slows with it; the current (`loco.current`, `mover.rs:871`), the
  slide and a base's momentum are added as today, unscaled. `on_water` is the last step's (written at the end of a
  step, `mover.rs:1188`, `:1247-1257`): right for a body already standing on its water floor. Not scaled, by design:
  a `Drive` root-motion window (`drive_weight`, `mover.rs:833-853`: dodge roll, attack lunge) blends its authored delta
  after the scale, so at full weight it keeps its authored distance in water (actions own their distances; revisit
  only if the owner flags rolls in water).
- Host `mw_environment_bevy/src/swim.rs` `swim` and `swim_bodies` (`:221-298`): write `loco.water_drag =
  medium.drag` on change, and clear it to 0 before the `Fly` skip (as `water_floor`). Player and NPCs alike (the
  player's action body and every mover).

**Tunables** (`sf_water` `swim.*` group, `gp`, both `Guess`):
| key | default | range | unit | what |
|---|---|---|---|---|
| `swim.wade.start` | 0.1 | 0.0..=0.5 | share of height | below it water does not slow a walker (ankles) |
| `swim.wade.min_factor` | 0.5 | 0.1..=1.0 | ratio | speed share at the swim entry; 1 = no wading slowdown (classic) |

**Classic seam.** OpenMW has no depth term (research): a classic preset sets `swim.wade.min_factor = 1.0` (factor 1
everywhere). Not built now (CONTRIBUTING "modern first").

**Net-ready.** Computed from the authoritative position and the CPU water query on the host, every tick; presentation
reads nothing back.

**Tests.**
- `sf_water` `swim_tests.rs`: `wade_factor_eases_from_one_to_the_floor` (1 at 0 and at `start`; non-increasing over
  0..=1 in steps of 0.01; exactly `min_factor` at and past `enter_fraction`; never below it; NaN gives 1);
  `medium_drags_only_waders` (dry 0, a wader at 0.5 h `1 - wade_factor(0.5)`, a swimmer 0).
- `sf_controller` `src/tests/wading.rs` (a new unit-test module beside `current.rs`, `water_floor.rs`):
  `water_drag_slows_a_walker` (a Ground mover on flat ground with the same intent, drag 0 vs 0.5: the second's settled
  horizontal speed is about half, finite); `water_drag_spares_a_swimmer_and_a_water_walker` (Swim mode, and a body on
  a water floor: speed unchanged by a set drag); `water_drag_is_not_saved` (a serde round trip drops it to 0, as
  `current.rs:95` and `water_floor.rs:138` do for theirs).
- `mw_environment_bevy` (beside `water_walk_tests.rs`): `a_wader_slows_by_depth` (a mover walking at a fixed intent
  from 0.2 m to 1.0 m of a flooded-interior pool on a ramp: its speed falls as the water deepens, stays finite and
  above `min_factor` of the dry speed, and `water_drag` is 0 again once it swims); `#[ignore = "measurement: ..."]`
  `wading_speed_by_depth` prints speed at 0.25/0.5/0.75/0.9 h and across the swim entry (look and feel: numbers, not
  limits). Plus `sf_save_bevy` tests (a new `Locomotion` field, skipped).

**Build rows.** WD-1a framework: `sf_water/src/swim.rs` + `swim_tests.rs` (tunables, `wade_factor`, `Medium::drag`),
`sf_controller/src/mover.rs` + its test (`Locomotion::water_drag`, the mover apply). WD-1b adapter:
`mw_environment_bevy/src/swim.rs` (write and clear the drag) + its test. WD-2 the owner check in the water lab.

**Review (WD-V, 2026-11-29).** Checked against code. Holds: `free.is_none()` is exactly `Ground` without a traversal
(`Free::of`, `mover.rs:594-601`); both host loops visit every awake body every tick with no early return, so a body
leaving the water (or entering a dry worldspace) gets drag 0 the next tick (`Dormant` movers keep their last value and
do not move); the swim side of the continuity is `move.swim.speed_scale` x Swift Swim (`swim.rs:354-361`), so Swift Swim
only makes the swim side faster; the numbers (knee 0.93, hip 0.75, exit 0.66 at enter 0.9; 0.54 at the framework's 0.7)
recomputed. Fixed: the NaN guard (`clamp` passes NaN) and the `enter_fraction <= start` step; `Medium::DRY` gets the
field; the gait reads planar velocity (cited, not "the graph"); root-motion `Drive` windows stay unscaled (stated);
`water_drag_is_not_saved` added (the `Locomotion` literal round trips in `current.rs`, `water_floor.rs`).

**As built (WD-1a, 2026-11-29, framework).** `sf_water/src/swim.rs`: `WADE_START`, `WADE_MIN_FACTOR` (in
`swim::TUNABLES`, now 7), `WadeParams` as `SwimParams::wade`, `wade_factor` (also guards a non-finite result),
`Medium::drag` (set in `medium` for waders only). `sf_controller/src/mover.rs`: `Locomotion::water_drag` (serde skip, 0
in `new`) and the scale right after `loco.motion.goals` (a non-finite drag is ignored). The host registers and binds
the two tunables already (`mw_environment_bevy/src/swim.rs` `add`, the lane's every-def-registered test needs it);
writing `water_drag` from `Medium::drag` is WD-1b, so the game does not slow waders yet.

**As built (WD-1b, 2026-11-29, adapter).** `mw_environment_bevy/src/swim.rs` `swim` and `swim_bodies` write
`loco.water_drag = medium.drag` when it changes (bitwise compare, no spurious change ticks) and clear it to 0 in the
`Fly` skip. Tests `wading_tests.rs`: `a_wader_slows_by_depth` (flat floors 0.2-1.0 m deep in a flooded interior, the
speed falls with depth, drag matches the rule), `a_swimmer_gets_no_drag_and_leaving_clears_it`; measurement
`wading_speed_by_depth` (framework enter 0.7, 1.8 m body): dry 1.97 m/s, 0.25 h 0.92, 0.5 h 0.63, 0.68 h 0.50, swimming
past 0.7 h 0.50 of dry: no speed jump at the swim entry. Floors per depth stand in for the spec's ramp (same rule, steadier).

**Owner check (WD-2, 2026-11-29).** WA-23 in `scene level-water` (the lab ramp is the wade strip), same sitting as
WA-22; reachability adds `the_players_body_gets_the_drag` (the player's `ActionBody` through `swim_bodies`).

## Later (not rows)

Drown sound loop and hit overlay; Water Walking's cast refusal past the depth limit and its message (magic lane,
`isWaterWalkingCastableOnTarget`), knocked out on water drowns (breath, once knockdown exists, OpenMW
`actors.cpp:1011-1018`), NPC paths over water at walk cost (NPC lane), a water footstep surface; a climb-out clip; swim attitude from the view;
NPC resurfacing AI (NPC lane); slaughterfish on `Swim` instead of the `Fly` scaffold (NPC lane,
`mw_walkers_bevy/src/walkers.rs:444-454`; they must get `swim_rise = 0` or SW-2 floats them to the surface); fall
damage none on a water landing (when fall damage exists); Use while swimming (OpenMW allows it; base rule `activate`
needs `Grounded`, `base_rules.ron:53`: interaction lane).

## Review (SW-V, 2026-11-27)

Adversarial pass against code and OpenMW @4337f4cd (`actors.cpp`, `activespells.cpp`, `spelleffects.cpp` read in
full around the cited lines). Fixed here: a Jump press in water went to the air jump buffer, so no climb-out could
start (SW-4 latch); `air.jump` never ended after a jump into water (Touchdown on water entry); the `swim_bodies` skip
of traversing bodies would have frozen `Swim` through the warp (dropped); the climb-out entry lacked the fields the
traversal rules carry and used a band past the high mantle's (now `(0.75, 1.25)`); creatures never drown (OpenMW
`isNpc()` gate); knocked-out drowning keys on the feet, not the head; the damage op is `PoolAdjust`; SW-3 breaks the
existing clamp test's distance; SW-7's tick counts were f32-fragile (dt 1/64); a sneak toggle would dive forever
(SW-5b). Checked and kept: every other `path:line` above, the Swim clamp, the current path, the graph params.
