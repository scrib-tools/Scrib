# Overgrowth procedural character animation: what the code does (2026-12-08)

Sources: GDC 2014 talk (Rosen), https://youtu.be/LNidsMesxSE, notes `.sessions/overgrowth-talk.md` (made from auto captions; cited as [T mm:ss]).
Code: https://github.com/WolfireGames/overgrowth, **commit 245fe4828631c84c0023d29d1525f5716ccb6106** (2025-03-20), shallow clone read, nothing run.
Licence: `LICENSE` is Apache-2.0; `README.md:23` says code is Apache-2.0 unless noted; `Data/Scripts/aschar.as:1-20` carries the Apache header. Per-file headers of the other files were not checked. Ported code needs a THIRD_PARTY_NOTICES entry. `Data/Animations` (the XML blend trees and clips) is **not in the repo**: all clip-side numbers (stride lengths, `ground_speed` per clip, `run_bounce`, `leftarm_blend`) are unconfirmed.
Paths: `aschar.as` = `Data/Scripts/aschar.as`. `mo.cpp` = `Source/Objects/movementobject.cpp`. Sim step is 120 Hz (`Source/Main/engine.cpp:6097`); `Timestep.frames()` counts 1/120 s steps (`Data/Scripts/aschar_aux.as:25-41`). Per-step factors below are converted to half-lives at 120 Hz (my arithmetic).

## Short answer

1. Overgrowth has no inertialization. A change of animation is a **crossfade**: the old clip keeps playing in a fade list while its weight falls linearly at `fade_speed` per second (5 = 0.2 s, 10 = 0.1 s) (`animationclient.cpp:90-120, 282-338`). Crouch/stand is the one real spring.
2. Crouch, landing and jump wind-up are **one scalar spring** `duck_amount` (k=120/s^2, damping 14/s, zeta about 0.64, about 7 % overshoot) that becomes the blend coordinate `tall_coord` (`aschar.as:9225-9232, 11845`). Landing and jump just kick its velocity.
3. Lean: whole body rotated about its centre of mass by `0.5 deg per m/s of speed + low-passed acceleration in deg per m/s^2` (`aschar.as:7921-7938, 13928-13931`).
4. The foot rule (`HandleFootStance`) runs only in stance/slow modes, not in normal running. Its anti-shuffle is a 0.1 m distance threshold on a target that equals the body position at rest.
5. Locomotion phase: clip frequency is scaled by `current speed / clip ground_speed`, and the two bracketing clips share one normalized time (`syncedanimation.cpp:247-300, 198-234`). Equivalent to distance-driven phase. Bounce is a parabola whose height falls with cadence (`syncedanimation.cpp:141-165`).
6. Reaching/bending: **no height-adaptive body**. Weapon pickup only sets the crouch depth from horizontal distance. Attacks and the knife pick clips from a height coordinate (`attack_height_coord`). Hips/legs adapt only through a leg-length-preserving hip solver. The idea that does carry over is the pelvis solver (Q7).

## 1. Transitions

- `SetAnimation(path, fade_speed)`: if the path differs, the current reader is copied into a fade list with `opac=1` and its own snapshot of the blend map; the new clip becomes current (`animationclient.cpp:90-120`, `326-338`). Each update the old reader still advances in time and `opac -= dt*fade_speed`; removed at 0 (`:282-301`). Final pose = `mix(new, old, opac)` per fading clip, newest last (`:304-324`). Several fades stack, so an interrupted fade is not cut: the half-faded clip fades with its own weight while the next starts (inferred from the list).
- A **negative** `fade_speed` means overshoot: speed = |x|*0.33, weight = `sin(opac*3pi/2 + pi)*opac`, negative lobe times 0.3 (`:331-334, 314-318`).
- Root motion of the fading part is kept: the share of translation/rotation that belongs to fading clips `(1-opac)` is carried as "overflow" into following frames (`:195-199`).
- Constants seen in script: movement clip 5.0 (`aschar.as:11978`), idle 5.0 (`:12012`), pose 6.0 (`:12009`), roll 4.0 (`:11866`), layers (pickup 4.0, knife 7.0, sheathe 8.0; `:10665, 7819, 3336`), post-landing idle 10.0 (`:8398-8399`), post-climb idle 20.0 (`:8047`).
- Layers (additive-mix, `add_mix(...,layer.opac)`) fade the same way, `opac` rising at `fade_speed*dt` (`:211-221`, `:352-368`).
- Crouch/stand and flips are not fades: see Q4.

## 2. Foot stepping (`HandleFootStance`, `aschar.as:11746-11830`)

Runs only when `stance_move` is true (`:11984-12003`): combat stance with a look target below speed 5 (`_stance_move_threshold`, `:229, 11887-11892`), walking slower than `_walk_threshold` 0.6 m/s with input (`:11899`), walking backwards, tethered. Normal running plays the `movement` clip (Q6) and does not use it. In `DoFootIK` the result is added to the animated foot (`:15168, 15204-15205, 15228-15230`); the same code is in C++ (`mo.cpp:2535-2720`; the script copy is dead code behind `if(true) return`, `:15138`).

Per foot (index 0 left, 1 right):
- `step_speed = max(2, 1.5*|v| + 1)` steps/s; a step takes `1/step_speed` s (0.5 s at rest, 0.14 s at 4 m/s) (`:11754, 11787`). Progress is linear 0 to 1 (`:11827`), no easing.
- Target = body position + `v*dt*(1 -/+ val)` (a 1-2 cm bias; `val` = cos between the right-minus-left animated foot vector and velocity) + `v * 0.5/step_speed` (half a step of travel ahead) (`:11757-11773`). Only when `|v|^2 > 0.001`; at rest target = body position exactly.
- Trigger: both feet planted and either foot's target is more than **0.1 m** from where it was planted (`:11775-11777`). Then the foot that is **ahead along v** lifts (`dot(diff,v)>0` lifts the right); at v=0 the left lifts (`:11778-11782`).
- Landing: planted at the live target, `progress=0`; if the other foot is now >0.1 m from its target it lifts at once, so a walk is a chain of alternating steps; otherwise both stay planted (`:11791-11798`). A step cannot be cancelled.
- Height: `min(0.1, sin(pi*p)*|v|^2*0.005)` m, so 0 at rest (foot slides), 2 cm at 2 m/s, capped 10 cm at about 4.5 m/s (`:11788`). Foot position is relative to the body so a planted foot stays in the world (`:11827-11828`).
- Step sounds from `|v|^2` bands 4 and 20 (`:11814-11822`).
- No endless shuffle (inferred from the code): the trigger is a distance, not a timer, and at zero velocity the target is the body position, so the landing foot ends at distance 0. Residual lead (e.g. 0.125 m at 0.5 m/s) can cause one more step, then it settles. A body turning in place never moves the target, so no step (matches the locomotion spec).
- When the stance mode ends the offsets decay `*0.9` per step (`:4031-4036`).
- Ground under each foot: ray from +0.2 to -0.6 m, height eased `mix(h, old, 0.8^n)` (about 22 ms half-life) and clamped to +-0.1 m of the last (`:15211-15225`); foot tilts to the ground normal, weight `1 - (anim_y - 0.05)*4` (`:15242-15251`).

## 3. Lean from acceleration

- `HandleAccelTilt` (`aschar.as:7921-7938`), on ground and `feet_moving`: `target_tilt = v*0.5/scale`; `accel_tilt = mix((v - old_v)*120/frames, accel_tilt, 0.95^frames)`; `target_tilt += accel_tilt/scale`; `y=0`. So `120*dv` is acceleration in m/s^2, low-passed (half-life 13.5 steps = 113 ms). Not moving: `target_tilt=0`, `accel_tilt *= 0.8^frames` (26 ms half-life). In the air: both reset (`:7934-7937`).
- Smoothing `UpdateTilt`: `tilt = lerp(tilt, target, 1 - k^frames)`, k = 0.9 on ground (55 ms half-life), 0.95 in air (113 ms) (`:4236-4241`).
- Applied in `FinalAnimationMatrixUpdate`: rotation about the **frame centre of mass** by `|tilt|/180*pi` (so the vector length is in degrees) around `cross(up, tilt)` (`:13924-13934`). No clamp on the angle was found. Example: 8 m/s run gives 4 deg, plus 1 deg per m/s^2.
- Air lean: `v_flat*2` (deg), minus-signed once falling, faded by `sqrt(|vy|/8)` near the apex (`:8057-8070`, `_tilt_transition_vel=8` at `:340`); a jump sets `target_tilt = jump_v*2` (`:7504`).
- Companion: the key body points are shifted to cancel the centre-of-mass change caused by the look rotation (`:14213-14223`), and in the air by the whole pose (`:14513-14517`).
- Facing from velocity, not input: turn rate `ts.step()*10` rad/s, target within 0.6 pi of the current facing (`:11918-11962`) [T 4:44-5:00].

## 4. Landing and crouch as a spring

- `UpdateDuckAmount` (`aschar.as:9225-9232`): `vel += (target - duck)*dt*120; vel *= 0.89^n; duck += vel*dt`. Continuous equivalent (my arithmetic): k=120/s^2, damping 14/s, omega 10.95 rad/s, zeta 0.64, overshoot about 7 %, period about 0.75 s. `duck_amount` is not clamped (`:9231` commented), so it can pass 1; it feeds `SetBlendCoord("tall_coord", 1 - duck)` (`:11845`) and the sync-group `overshoot` option extrapolates beyond the end keys (`syncedanimation.cpp:206-222`; inferred link).
- Targets: crouch key 1; while moving in stance `mix(1, 0.3, min(1, speed/5))` (`aschar.as:7454-7462`); knife throw at a low target `max(target, -height_rel)` (`:7468-7477`).
- Landing (`Land`, `:8387-8454`): on a hard landing (velocity into the ground, dot > 0.3) `duck=1`, `target=1`, `duck_vel = 10*0.3 = 3` (`:8398-8431`, the speed-scaled version is commented out at `:8398`). If crouch is held `duck_vel = max(6, duck_vel)` (`:8441`). A soft landing only plays a sound. Then input sets the target back to 0 and the spring stands up. Landing is a snap plus kick, not proportional to fall speed.
- Jump wind-up: `duck_vel = 30*(1 - 0.6*duck)` and 0.04 s delay before take-off (`:7495, 7502`). Climb-up: `duck=1, vel=2` (`:8044-8046`).
- Ledge hang uses another spring: `vel -= angle*dt*n*30`, `vel *= 0.97^n` (`:14299-14301`).

## 5. Per-bone softness / secondary motion

C++, not script: `mo.cpp:1762-1862` (arms; script copy `aschar.as:12640-12680`), plus head/chest springs in `FinalAnimationMatrixUpdate`.
- Arms: Verlet-style points (shoulder, elbow, wrist) with drag 0.92^n; each frame the point velocity relative to body velocity is damped, then pulled toward the animated pose by `1 - stiffness^n`; stiffness `mix(0.9, 0.97, arm_loose)`, `arm_loose = 1 - speed/max_speed`, 0 in combat or flipping, 0.7 airborne, minus threat (`mo.cpp:1769-1788, 1795-1807`). Then a hinge/length constraint with strength `0.75*(1 - softness_override)` (`:1838-1861`).
- **Per-animation parameter:** `softness_override` is read from the pose's status key `leftarm_blend`/`rightarm_blend` (`:1808-1809`): 1 = ignore physics (also forced on ledges and on teleport, `:1814-1822`). This is the per-bone-per-animation softness of [T 12:43-13:20]; the values live in the missing XML.
- Chest and head: damped springs on look angles: `vel *= damp^n; vel += (target-angle)*stiff*n; angle += vel*dt*n` with torso 0.93/0.5, head 0.9/0.8 in action, 0.99/0.03 and 0.9/1.0 in idle (`aschar.as:14162-14185, 14932-14934`). Computed: torso omega 7.7 rad/s, zeta 0.56.
- Idle sway: random target centre-of-mass offset every 0.7-4 s, x +-0.05 m, spring 5/s with 0.97 damping, adds a 0.25 rad/m chest/hip roll (`:14408-14447`).

## 6. Phase from distance, walk/run blend, bounce

- Clip groups are XML blend trees (`SyncedAnimationGroup`): clips sorted by a blend coordinate; the two neighbours are mixed with weight `(c - a)/(b - a)` and **both evaluated at the same normalized time** (`syncedanimation.cpp:82-124, 169-196`) [T 5:54-6:19].
- Frequency of the group = `mix(f_prev*speed/gs_prev, f_next*speed/gs_next, w)` where `gs` is the clip's authored `ground_speed` (`:247-300`; `speed` = the `ground_speed` blend value set from flat speed / char scale, `aschar.as:11979-11980`). The reader advances `t += dt*frequency` (`animationreader.cpp:61-76`). So cadence is proportional to speed: phase advance per metre is constant per clip = the surveyor wheel [T 5:23-5:49], with the stride blend (both clips and both frequencies blended in sync). Inferred: it is time-integrated, not recomputed from distance, so a reversal is a speed change, not a phase jump. Code quirk: `next_freq_mult` is reset by the check on `prev_anim.ground_speed` (`:289-294`).
- Bounce (`:141-165`): per clip `run_bounce`; `f = max(2, freq*speed/gs)`; half-cycle `T=0.5/f`; `v0 = -T*g`; `y += (v0*t + g*t^2)*bounce` with t = phase within half cycle / f. A parabola back to zero at T, height `~ |g|/(4 f^2)*(0.25)`, so it shrinks quickly with cadence: bouncy slow, flat fast [T 6:24-6:45]. Off in the air (`center_offset` zeroed, `:231-233`).
- Crouch variants are further groups on `tall_coord` (talk: 6 loco + 2 stand keys [T 7:27-9:00]).

## 7. Reaching and bending to a target height

Searched `aschar.as`, `ledgegrab.as`, `fliproll.as`, `mo.cpp` for: pickup, `get_weapon`, `height_rel`, `rel_height`, `attack_height`, `duck`, `GetIKTarget`, `hip`, `height_under_ledge`.
- **Weapon pickup:** within `_pick_up_range` 2 m: `target_duck_amount = max(target, 1 - |flat_dir|^2)` with `flat_dir` clamped to length 1 (`aschar.as:10672-10690`, `:581`). It depends on horizontal distance only, never on the item's height. The pickup itself is a layered clip `r_pickup.anm` (fade 4.0) started when an arm's IK target is within 0.9 m of the item (`:10643-10667`); the eyes look at the item (`:4257-4259`).
- **Attacks/throws:** `attack_height_coord = target_avg_y - (own_y + 0.45)` set each frame (`:9505-9508`, `:7812-7815` with +0-0.2 random). It is a blend coordinate between authored clips (low/mid/high). Not procedural bending.
- **Hips follow feet:** `DoHipIK` (`:15281-15354`, C++ `mo.cpp:2803`): hips are moved so each leg keeps its animated length from the (ground-adjusted) foot, x/z kept, hip tilt limited to `max(0, 0.2 - 0.2*flat_speed)` rad, hip offset eased `0.95^n` (113 ms). This lowers/raises the pelvis on stairs and slopes.
- **Ledges:** body is placed by physics at `_height_under_ledge` 1.05 m below the ledge (`ledgegrab.as:27, 931, 1020`); hand targets come from a swept sphere to the ledge, +0.1 m arc offsets and weight dips while moving (`ledgegrab.as:60-114, 198-209`); whole body rotated about the ledge by a spring (`aschar.as:14318-14333`).
- **Not found:** any spine bend, knee bend, or pelvis-height solve toward a target's height. Spine/chest rotation exists only toward a look direction (`:14857-14981`), clamped to +-1 rad, with half the rotation applied at two abdomen points (`:14965-14971`). So the answer for bending over benches of different heights is "nothing found".

## Worth taking, in order

1. **Crouch/reach depth as one spring scalar feeding a blend coordinate.** Replaces nothing; adds a `Spring1D` state per character (k, damping, impulse, target) that drives a 1-D blend between a stand and a bend/crouch pose, with the coordinate allowed to overshoot. Kind: small op + 3 tunables. For benches: author the pose pair, set target from `(bench height, hand reach)`; it still needs our own solve (see 4). Landing and "ease into the crouch" come free.
2. **Hip/pelvis leg-length solver (`DoHipIK`).** Adds to our foot locks/two-bone IK: after feet are placed, move the pelvis so each leg keeps its animated length, horizontal position kept, rotation limited, offset smoothed 100 ms. Kind: small op in the IK pass, no new data. This is the closest thing to pelvis height adaptation in the code.
3. **Acceleration lean about the centre of mass.** We have a `Lean` op (lateral acceleration, ground grade); take the formula pieces it lacks: forward/back acceleration term, `0.5 deg per m/s` speed term, 113 ms low-pass, 26 ms decay at stop. Kind: tunables on the existing op.
4. **Height-keyed blend coordinate (`attack_height_coord`).** For workbenches: a clip set (low/mid/high bend) blended by `hand_target_y - pelvis_y`. Kind: data (clips + a coordinate name), reuse of our blend nodes. This is what the code does for height, not a solver.
5. **Step rule as an idle/slow layer** (already in the locomotion spec): add the specifics: step time `1/max(2, 1.5v+1)`, lead `0.5/step_speed`, 0.1 m trigger, lead foot first, step height `v^2*0.005` capped 0.1 m, chain-step on landing. Kind: small op, 6 tunables.
6. **Per-clip softness key** (`leftarm_blend`): a per-clip, per-limb 0..1 weight that switches secondary motion off. Kind: data field on our clip/state records + one spring op.
7. **Bounce parabola from cadence** instead of authored vertical hip motion: tiny op, only if our walk clips lack bounce.

## Not worth it

- Crossfade-with-linear-opacity transitions: our inertialized joins are better (no second clip evaluated, no foot pops).
- Landing as a fixed kick: not scaled by fall speed (the scaled version is commented out, `aschar.as:8398`). Keep our own, scale by impact.
- Time-integrated phase scaled by speed: we already have distance-driven phase; theirs gives nothing new, and its `next_freq_mult` check looks like a bug.
- Leg IK itself (`mo.cpp:2826-2892`): iterative length constraints, not an analytic two-bone solve; ours is cleaner.
- Active ragdoll and flip curves [T 9:08-10:17, 14:05-18:20]: outside our scope (combat/NPC bench work).

## Open / unconfirmed

- Clip-side constants (`ground_speed`, `run_bounce`, `*_blend` values, blend-tree coordinates) are in `Data/Animations`, absent from the repo.
- No clamp on lean angle found, but upstream callers of `target_tilt` were only grep-checked for assignments I listed.
- Sign/direction of the lean rotation (toward acceleration) is inferred from the axis formula, not run.
- Per-file licence headers for files other than `aschar.as` not checked.
