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
  matches `air.fall` (`base_rules.ron:12-18`, states `[AirRising, AirFalling]`); `Jump` needs `Grounded`/`Coyote`
  (`base_rules.ron` `air.jump`; `step.rs:409`); `Sneak` held sets `Mode::Sneak` (`step.rs:907-916`) and gait `Sneak`.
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
| Stamina in water | splits: BotW/RDR2 drain (exhaustion sinks), Skyrim/GTA mostly free (E) | fatigue drain while swimming (`character.cpp:2161-2194`) | **owner Q2** (SW-13 parked) |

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
(default `move.swim.speed_scale`). The land gait still picks the stroke (walk = slow stroke, run, sprint = fast stroke),
so animation and AI keep their gaits; a host writes a per-body scale for effects (Swift Swim, SW-12) and later the
classic Athletics formula.

### Steering and the dive (SW-4, SW-5, `sf_action`)

- `Sense::swim: Option<SwimSense>`, `SwimSense { below_top: f32 }` (metres the feet are under the swim top, >= 0), filled
  by `sf_action_bevy` from `body.loco.mode` (`Swim { surface }` -> `below_top = (surface - swim_depth).max(0.0)`).
- `Phase::Swimming` (true while `swim` is some); `AirRising`/`AirFalling` and `Coyote` are false while swimming, so
  `air.fall` and `air.jump` never start in water. New base rule `loco.swim` (`category: Locomotion`, `states:
  [Swimming]`, slots `["loco.move"]`: the graph picks the swim clips from its `swimming` parameter, SW-6).
- While swimming `update_mode` never gives `Mode::Sneak` (Sneak held is the dive key); sprint stays (the fast stroke).
- `intent()` in water: the stick's direction as on land; when `below_top > move.swim.pitch_below_m` the stick's
  forward axis is rotated by `command.view.pitch` (look down + forward = deeper), at the top it stays flat (modern: no
  accidental dive at the surface; the classic seam is pitch steering everywhere). Then a vertical term
  `(jump_held - sneak_held) x move.swim.vertical_ratio x run forward speed` is added, **also with no stick** (the
  dispatch at `step.rs:543-547` gives `rest()` today: the swimming branch replaces it). Both keys held: 0. The mover
  then applies the swim scale (SW-3).
- Bindings unchanged: Jump (Space / pad South) and Sneak (Left Ctrl / left stick click) are the free camera's up and
  down keys already (`mw_controls_bevy/src/lib.rs:371-398`). Net-ready: no `Command` change.

### Breath and drowning (SW-7 rule, SW-8 system)

Pure rule `sf_water::breath` (Bevy-free, beside `swim`):

```rust
pub struct BreathParams { pub hold_s: f32, pub refill_s: f32, pub damage_per_s: f32, pub submerged_fraction: f32 }
pub struct Breath { pub left_s: f32 }                          // full = hold_s
pub struct BreathInput { pub submerged: bool, pub water_breathing: bool, pub knocked_out: bool }
pub fn submerged(immersion: &Immersion, height: f32, p: &BreathParams) -> bool  // depth >= fraction x height
pub fn step(b: &mut Breath, input: BreathInput, p: &BreathParams, dt: f32) -> f32 // health damage this tick
```

- Submerged without water breathing: `left_s` counts down; at 0 the step returns `damage_per_s x dt` per tick.
  Knocked out while submerged: `left_s = 0` at once (OpenMW). Water breathing: no countdown (the timer refills).
- Not submerged (or breathing water): `left_s` rises by `hold_s / refill_s x dt` (`refill_s = 0`: full at once, the
  classic rule). No damage.
- `hold_s` changed live (a mod layer): `left_s` is clamped to it.

Game system `mw_environment_bevy/src/breath.rs` (`FixedUpdate`, after `swim`/`swim_bodies`): every non-flying
`ActionBody` or `Mover` with `Stats` gets a `Breath` component the first tick it is submerged (removed when full and
dry, so the query stays small); immersion from the same capsule as `swim.rs` (`capsule`, `:64`); water breathing =
`Effects` magnitude of effect 0 > 0; damage sent as one `StatCommand { owner: stats.owner, cause: Rules, ops: [health
damage] }` per tick with damage. The adapter puts `fHoldBreathTime` -> `swim.breath.hold_s`, `fSuffocationDamage` ->
`swim.breath.damage_per_s`, `1 / fSwimHeightScale` -> `swim.breath.submerged_fraction` on the `Mod` layer (the pattern
of `swim.rs:49-52`). Who never drowns (creatures that live in water) is read from the OpenMW rule at build time (SW-V
checks `actors.cpp:989-1051` for the creature case). Drown sound and the player's hit overlay: later rows (audio, HUD).

### Climbing out (SW-10)

A traversal rule `traverse.swim.climb_out` in `traversal_rules.ron`: `classes: [Jump, Up]`, `need_forward: true`,
`states: [Swimming]`, probe `Obstacle(classes: [Mantle], height: (0.75, 1.4))` (in capsule heights from the feet: a
swimmer's feet are `0.75 h` under the surface, so a lip from level with the water to ~1.2 m above it for a 1.8 m
capsule), owner `Warp(target: LedgeTop(inset: 0.4), ...)` and slot `traverse.mantle.high` (the high mantle's clip:
Morrowind has no climb-out clip; a dedicated clip is an animation-lane follow-up). The context probe already runs on a
Jump press (`sf_action_bevy/src/lib.rs:333-338`); `swim_bodies` must leave a body alone while `loco.traversing` (a warp
owns it), and the warp ends in `Ground` on the ledge, where the swim rule finds it dry.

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
  (`swim.rs` tests): `Swim{1.0} -> Swim{1.1}` None, `Ground -> Swim` Some(true), `Swim -> Ground` Some(false),
  `Ground -> Ground` None.
- **SW-2** surface return, `sf_controller/src/mover.rs` (+ `tests.rs`): `MoverParams::swim_rise`, `move.swim.rise_mps`.
  Test `idle_swimmers_rise_to_the_top`: a swimmer 2 m under its top (flat water, no floor near) with zero intent
  reaches the top within `2 / 0.8 + 1` s and then stays within 1 cm of it for 2 s, never above it; with intent Y -1 it
  sinks to the bed (the existing `swimmers_stop_at_the_surface_and_the_bottom` stays green).
- **SW-3** swim speed, `mover.rs` (+ tests): `MoverParams::swim_speed_scale`, `move.swim.speed_scale`. Test: a run
  intent of 4 m/s in `Swim` settles at 2.0 +- 0.05 m/s; the same intent in `Ground` at 4.0 (unchanged); current still
  added unscaled (1 m/s current + zero intent = 1 m/s).
- **SW-4** swimming phase, `sf_action` (`step.rs` `Sense`, `rule.rs` `Phase`, `base_rules.ron` `loco.swim`) +
  `sf_action_bevy/src/lib.rs` (fill `Sense::swim`). Tests (sf_action step tests): a swimming sense runs `loco.swim`,
  never `air.fall`; a Jump press is refused; Sneak held gives a gait other than `Sneak`; an action-body app test: a
  body in `Swim` gets `Sense::swim` with `below_top` = `surface - swim_depth`.
- **SW-5** dive and pitch steering, `sf_action/src/step.rs` `intent()` + tunables. Tests: at the top, Sneak held and no
  stick -> `y < 0`, horizontal 0; at the top, view pitch -45 deg + forward stick -> `y == 0`; 1 m under the top, same
  input -> `y / horizontal = -1 +- 1e-3`; Jump + Sneak held -> `y == 0`; on land nothing changes (existing tests).
- **SW-6** graph hook, `mw_player_bevy/src/avatar.rs` (+ `tests_avatar.rs`): `swimming` set from the mode. Test: the
  player's graph reads `swimming == true` the tick its body is in `Swim`, false back on `Ground`.
- **SW-7** breath rule, `sf_water/src/breath.rs` + `breath_tests.rs` + `lib.rs` mod/TUNABLES. Exact tests: hold 20 s at
  60 Hz: no damage for 1200 ticks, tick 1201 returns `3 / 60`; refill 2 s from 0: full after 120 ticks, half after 60;
  refill 0: full in one tick; water breathing submerged: no countdown, no damage; knocked out submerged: 0 at once;
  `submerged`: depth 1.98 of a 1.8 m capsule at 1.1 -> true, 1.97 -> false; `hold_s` lowered below `left_s` clamps.
- **SW-8** breath system, `mw_environment_bevy/src/breath.rs` (+ `lib`/`water::add` wiring, manifest: `sf_stats_bevy`,
  `sf_effects_bevy`, `mw_effects` if not reachable already; `deny`, `hakari`, `bevy_variants`). Test (headless, the
  float/swim test water): an action body with `Stats` (health 100) held 3 m under a lake loses `3 x (t - 20)` health
  (+- one tick) by `t = 25 s`, none before 20 s; with a running Water Breathing effect none; lifted out it refills and
  its `Breath` is removed when full; the GMSTs land on the `Mod` layer when the records have them.
- **SW-9** breath bar, `mw_player_bevy/src/hud.rs` (+ test): shown iff the player's `Breath.left_s < hold_s`, fill =
  share left. Test: hidden dry, shown at 50 % with fill 0.5, hidden again when full. Look: owner check in SW-11.
- **SW-10** climb out, `sf_action/src/traversal_rules.ron` + `mw_environment_bevy/src/swim.rs` (skip `traversing`).
  Test (`sf_action_bevy` headless traversal harness): a swimmer at a quay whose top is 0.5 m above the water presses
  Jump facing it -> `traverse.swim.climb_out` starts and the feet end on the top; a quay 1.5 m above the water is
  refused (out of band); `swim_bodies` leaves a traversing body's mode alone.
- **SW-11** owner check WA-18 (`visual-checks/terrain-water.md` + index line, QUESTIONS.md): after SW-1..SW-10, a
  Seyda Neen sea scene: dive (Ctrl), rise (Space), let go (floats up), swim clips, breath bar, drown, climb onto the
  dock. Reachability first (CONTRIBUTING loop rule): a headless test over the real cell (records present, else skip)
  that the water query swims the player at the scene's water point and the context probe finds a `Mantle` obstacle in
  the climb-out band at the dock; the entry names that test.
- **SW-12** Swift Swim, `mw_environment_bevy/src/swim.rs`: per body `swim_speed_scale = move.swim.speed_scale x (1 +
  0.01 x SwiftSwim magnitude)` (OpenMW `actor.hpp:28-34`), written only on change. Test: magnitude 50 -> 1.5 x the
  base scale; effect gone -> base.
- **SW-13** stamina in water: **PARKED (owner Q2)**. Recommended: plain strokes free, the sprint stroke costs stamina
  by the land sprint's rule (`sf_combat/src/step.rs:243`), exhaustion ends the sprint stroke and never drowns.

## Later (not rows)

Drown sound loop and hit overlay; Water Walking (walk on the surface); a climb-out clip; swim attitude from the view;
NPC resurfacing AI (NPC lane); slaughterfish on `Swim` instead of the `Fly` scaffold (NPC lane,
`mw_walkers_bevy/src/walkers.rs:444-454`); fall damage none on a water landing (when fall damage exists).
