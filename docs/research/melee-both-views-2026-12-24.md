# Melee in both views: plan for rows B and C (2026-12-24)

Read in code only: nothing was compiled or run. **Confirmed** = read in code or a ledger line; **suspected** = the test named
decides. Paths: `sf_*` in `superfargoth/crates/`, `mw_*` in `bevyrrowind/crates/`. Line numbers of commit b8847eaeb.

## 1. Third person: why the lean landed 5 of 8

**Path, tunable to sweep.** `combat.lean.enabled` -> `mw_player_bevy/src/combat.rs:378` `CombatData.lean_rate` ->
`sf_combat_bevy/src/lib.rs:451` `CombatCtx.lean_rate` -> `sf_combat/src/step.rs:150` `lean`, `:167` `lean_want`, `:200`
`solve_lean` -> `FightState.lean` -> `:144` `bent`, called by `sweep` (`:753`, `:772`). The sweep reads **the baked socket track
plus the lean as maths**, never the drawn pose; the graph's `AimPitch` only draws the same angle (`mw_player_bevy/src/avatar.rs:366-371`).
So a graph fault cannot cause a miss. The switch does reach the sweep.

**The three misses are not one fault** (ledger `combat-feel.md:135`, BG-456): two light2 without a lock, 40 to 49 degrees off,
0.45 m to the left; one light1 upward (+0.64 m, 1.19 m away), 34 mm short. Downward 2 of 2.

| # | Cause | Where | Status, and the test that shows it |
|---|---|---|---|
| a | Sideways, not height. Beyond `combat.soft_aim.cone_deg` 30 a swing has no target: no `Turn` to the foe, no step-in. The lean still picks her (`cone: 50` of `sword_1h.ron`) and bends in a swing that points past her | `sf_combat/src/aim.rs`, `sf_action/src/step.rs` `write_clip`/`step_in`, `step.rs:180-185` | Code confirmed; explains 2 of 3. The headless height runs always face the target. Test: `at_a_person` with `Stand { up: -0.75, turned: 45, cone: 30 }`, then `cone: 45` |
| b | No margin on a graze. `least` returns 0 as soon as the upright blade touches at all; only a bent blade must go one radius deep | `sf_combat/src/lean.rs:85-88` against `step.rs:244` | Code confirmed; best lead for the 34 mm (upward the upright blade touches anyway). Test: upright gap of -5 mm, target moves 3 cm back before the window |
| c | A frozen guess. The solver uses the target's place and pose **now**, then holds the angle from the first window on. In the game she walks, steps in and swings; headless the defender has `presses: None` | `step.rs:176-178`, `:212-228`; `swing_contact_tests.rs` `run_on` | Code confirmed, share of the misses suspected. Test: defender mashing Light, and one walking back at 1.4 m/s |
| d | The unfinished step-in. A target beyond the blade is pulled to its reach as if the lunge were done; the step runs on through the window and stops at a `held_stop` measured upright on level ground (`npc.rs:424` `blade_reach`, y = 0) | `step.rs:215-217`, `sf_action/src/step.rs:759`, `sf_combat_bevy/src/lock.rs` `lands` | Suspected. The headless distances (0.7 to 1.3 m) nearly never step in. Test: the same heights at 1.5, 1.7, 1.9 m |
| e | `ahead` takes the nearest living body, a companion or bystander too; soft aim never does | `step.rs:185-194` | Code confirmed; not seen in that fight. Test: a non-hostile body nearer than the foe |

Unlikely by reading: the rate (4 degrees a tick), rig scale and the reach prefilter (both handled). "Every time headless" holds for a standing person in front
only; against a rat's limbs it was 18 of 24.

**Steps, one commit each**
1. `swing_contact_tests.rs`: `Target` gets the defender's presses and walk; rows for a to e (ignored measurement, prints). The
   numbers before any fix go in the ledger.
2. `lean.rs` `least`: upright wins only when it is also `depth` deep; otherwise the smallest lean that is, else the deeper of the two.
   Update `the_least_lean_that_reaches_is_taken` (it asserts 0 for a graze).
3. `ahead`: hostile bodies only, within the soft aim's cone. A swing leans where it also turns. The sheet's `cone` goes or becomes a cap.
4. Only if step 1 shows c or d: aim at the place expected at the window's middle (target velocity from `Body.prev_pos`; own remaining
   step from `held_stop`). Do not steer inside the window: the held line is the dodge rule.

Switch: `combat.lean.enabled` (exists, off in the game); the cone slider is row A's. Regular tests, synthetic and in `sf_combat/tests/combat.rs`
beside `a_swing_leans_down_to_a_low_target`: moving target, bystander, graze. Risk: step 2 bends some level swings by 3 to 6 degrees;
the test "same size, same ground: no lean" must stay green (it is a deep hit), else keep the graze rule below a height difference.

## 2. First person: the blow follows the pitch

**Today (confirmed).** The pitch already travels: `Command.view.pitch` (`sf_action/src/command.rs:143-171`, up positive, filled by the
look). Only swimming, look limits and shots use it; `write_clip` takes `view.yaw` alone, and combat's `Unit`
(`sf_combat/src/step.rs`) has no command. NPCs write `face_view = true, pitch: 0` (`sf_combat_bevy/src/npc.rs:569`), so "face_view means
use the pitch" would break them. `AimPitch` is in `mw_humanoid.animgraph.ron:586` (chest, upperChest), not in the arms' or the creatures'
graph. For the own body in first person it is fed 0 (`avatar.rs:366`), because the arms hang on the look (`fp_arms.rs` `ArmsClips.eye`): the
player sees a pitched blow while a level one is swept.

**Rule.** New input `Command.swing_pitch: Option<f32>` (`#[serde(default)]`). `Some(p)`: the blow goes there. `None`: toward the target, by the
solver of part 1. Fight code never asks which view it is. The first-person input shell writes `Some(view.pitch)`; third person, NPCs and
scripts leave `None`. Both end in the same `FightState.lean`, so sweep, saves and co-op need no second path.

**Steps**
1. `sf_action/command.rs`: the field and a setter on `InputSampler`; `mw_player_bevy/src/combat.rs:789` `face_view` turns it on. Nobody
   reads it yet. Test: sampled each tick, absent in third person, old serialized commands still load.
2. `sf_combat`: `Unit.swing_pitch`, filled in `sf_combat_bevy/src/lib.rs` where units are built. `lean_want`: `Some(p)` ->
   `(-p).clamp(-up, down)` of the sheet's `LeanDef` (lean is positive **down**, the view positive **up**), committed at the first window as now.
   `CombatCtx.lean_rate` 0 means "all off" today: split it into the rate and two switches, or this one cannot work with the lean off.
3. Drawing: keep 0 for the own eyes (else `camera.fp.rig` dips with the chest), draw the bend for every other viewer. `PlayerView` is one
   global value: make the test "the body whose eyes this camera uses". Check `camera.fp.arms` off separately.
4. Switch on the panel, off in the game.

Switch: `combat.lean.view_pitch.enabled` (Net::Gameplay, `sf_combat::ALL_TUNABLES`, read beside `combat.rs:378`). Tests in `combat.rs`: foe 0.75 m
lower, `Some(-40 deg)` lands and `Some(0)` misses; foe higher with a positive pitch; `None` gives the bit-same result with and without
`face_view`. In `swing_contact_tests.rs`: `face_view` with the pitch toward the defender's chest,
the heights of part 1.

Limits: attacks clamp the look to -45..20 degrees (`sword_1h.ron` `look`), the lean to 55 down, 25 up. The eye (1.62 m) and the pivot (0.78 of the
height) are not one point, so close up the blade passes a little beside the crosshair; measure at 0.7 m before correcting. Looking at a chest 1 m away on level
ground is about -23 degrees: check that all three lights still land there; if not, add the smallest solver correction **around** the pitch,
at most a few degrees, as a tunable.

## 3. C: light hits that show

**Today (confirmed).**
- `escalate` returns `Held` -> `Tier::Additive` (`poise.rs`); `ReactionTable::lookup(Additive, _)` is `None` (`react.rs`), so no move is
  forced (`step.rs` `land`). `HitLanded` still goes out with tier, side, point, guard. That event is the hook.
- NPCs only: `hit_tint.rs` asks for a `Stagger` for `Additive` too, but Delirium shows nothing on lights (BG-195), only runs with the tint
  messages, and skips the player. Refused, it kicks `HitReact()` (in the humanoid and creature graphs).
- Clips: Hit1 front, Hit2 left, Hit3 right, Hit4 back (`sources.ron:741-757`); creatures Hit1. Today they play as full-body moves in
  slot `full`, over any swing. The `upper` slot lies **under** `full`, so a flinch there is invisible during a swing.
- Accents are the pattern to copy: one additive pose per clip part, mask `upper` (from `chest` up, no legs), over `full_slot`, weight set
  by the host each frame (`mw_humanoid.animgraph.ron:500-523`, `avatar.rs` `accents`). The arms' graph has the same chain.
- Camera: the struck player gets trauma, no direction; the kick is the attacker's only (`sf_combat_bevy/src/feel.rs`). Shake and kick are
  multiplied on after the look (`sf_camera_bevy/src/lib.rs:770-772`) and never enter `Command.view`: the safe place.

**BG-415 is true, and wider.** `HitFeelTable.tuning` comes only from a file's `tuning:` (`sf_combat/src/feel.rs:352`) or the defaults;
`mw_player_bevy/src/hit_feel.rs:174` copies the old value into itself; `combat.rs:347` `read_tunables` never touches it. So all
`combat.feel.stop|weight|guarded_scale|trauma|kick.*` and `rumble.strong|weak|s` do nothing in the game. `combat.feel.enabled` is not read
either: only the panel's switch works. What does arrive: `rumble.enabled` and `thud.*` (`ThudFeel`). Even wired, `stop.*` will not change the
sword, whose rows set their own `stop`.

**Steps**
1. BG-415: `FeelTuning::from_values(read)`; `read_tunables` writes `movesets.feel.tuning` and `next.hit_feel`. Test: an override of
   `combat.feel.trauma.small` changes the `HitFeelCue`, and survives a reload of the rows.
2. Event to state, engine side (`sf_combat_bevy`): on `HitLanded` with `Additive` and `Unguarded`, a presentation component
   `Flinch { side, since, strength }`; a new hit restarts it. Never saved, never read by the fight.
3. Show it, third person: additive poses `flinch.front|left|right|back` over the last accent, from the Hit clips' strongest frame minus their
   first (the accents' cut, `mw_graphs` clip parts; needs a bake), mask `upper`, weights from `avatar.rs`: up in 0.05 s, out in 0.25 s
   (`Guess`). Which clip per side is data in the graph file. Creatures: their graph has neither mask nor additive chain; first ship
   `HitReact` kicked directly from the event, the clip later.
4. First person: the same weights into the arms' graph (`fp_arms.rs` `drive`; `next.params` is empty while a clip plays, so set them apart)
   and a short roll and pitch away from the blow's side beside `ViewKick`, scaled by the comfort setting.
5. Switch on the panel, `level-sparring`.

Switch: `combat.flinch.enabled` (Net::Presentation, off); `combat.flinch.{in_s,out_s,strength,swing_share,view_deg}`. `swing_share` (0.4) weakens it during
an own swing, because the drawn blade then leaves the swept one.
Tests: a held pool struck in mid-swing keeps `mov`, clock, feet and yaw bit-equal with the switch on and off; the weight rises and returns to 0; legs
keep their pose; player and NPC alike; in first person `Command.view` is unchanged while the camera moves; held guard: none.
Risks: head shake (test at strength 1 with the eye rig on: the eye sits on the head joint); two layers on NPCs (tint plus
flinch): the panel's Hit push at 0 shows each alone; hit-stop holds the swing, not the flinch, which runs on frame time.

## 4. Order
BG-415, B1 steps 1 to 3, B2, C. B1 step 3 and B2 step 2 both edit `lean_want`: one builder. C touches neither.

## 5. Shipped games
From the engine code Valve publishes, opened 2026-12-24:
- Team Fortress 2's melee reads the view pitch once, at the moment of the hit, and aims without the camera kick ([tf]).
- Half-Life 2 kicks the victim's view pitch by 2 degrees on a melee hit ([hl]).

For row B: the pitch of the blow is the look's, read as it lands, not held from the window's start as part 2 says. (decided by the agents, owner to confirm)
For row C: a kick of the camera never enters `Command.view`.
Not sourced: Elden Ring, Dark Messiah, Chivalry 2, Mordhau, Avowed. What was found on them was decompiled or extracted game data and is left out (clean room).

[tf]: https://github.com/ValveSoftware/source-sdk-2013/blob/20709ee115/src/game/shared/tf/tf_weaponbase_melee.cpp#L423
[hl]: https://github.com/ValveSoftware/source-sdk-2013/blob/20709ee115/src/game/server/player.cpp#L1372

## 6. What the tests said (2026-12-24, made-up sword, no install)
Causes b, c and e failed a test and are fixed (that they were the misses in the game is not shown) (`sf_combat/tests/combat/lean.rs`); c was 12 of 60 swings at a low target that moves, all of
them at somebody running in. Cause d did not show: with the step-in through the window a target 0.5 to 0.9 m lower was struck from 1.0
to 1.8 m, before any fix. Cause a is not the lean's: beyond `combat.soft_aim.cone_deg` a swing still goes past, by design until the owner
has felt 45. Nothing here was counted on the real clips.
