# First-person eye: how shipped games do it (research notes, 2026-12-26)

Sources read at these commits: Quake `bf4ac42`, Quake-III-Arena `dbe4ddb`, halflife `b1b5cf5`, faith-runner `2e8b92d`,
sinhonor `d3071eb`, OpenMW `c2f38ad`. Nothing was run from them.

**Units.** Quake/HL: 1 u taken as 2.54 cm (ASSUMPTION, unconfirmed). OpenMW: 69.99 u = 1 m
(`components/misc/constants.hpp:11`), so 1 u = 1.43 cm.

**Licences.** Quake 1/3 GPL-2.0-or-later (`view.c:7`, `cg_view.c:10`); OpenMW GPL-3.0; faith-runner MIT; sinhonor MIT/Apache;
HL SDK free-distribution-only, non-free (words only below). **Clean-room warning:** faith-runner and sinhonor carry constants and
behaviour traced from the commercial games' install/decompilation (`tools/me-extract/decompile.py`, function addresses in comments;
sinhonor `NOTES.md`). Treat as design reference; ask before porting.

## 1. Eye attachment and smoothing

| Game | Eye is | Smoothed | Never smoothed |
|---|---|---|---|
| Quake 1 | entity origin + `viewheight` + bob (`view.c:892-893`) | upward stair steps only, 80 u/s (2 m/s), max lag 12 u (30 cm) (`view.c:961-979`) | angles = `cl.viewangles` (`:902`), horizontal position |
| Quake 3 | predicted origin + fixed viewheight 26 (crouch 12) (`bg_public.h:50-51`) + offsets | steps: linear 0.2 s, cap 32 u (`cg_view.c:297-302`, `cg_event.c:586-594`); crouch 0.1 s linear; landing; prediction error 0.1 s (`cg_predict.c:554-571`) | look angles; horizontal (except net error decay) |
| Half-Life | predicted origin + view height 28 (duck 12) + bob (`view.cpp:517-525`) | upward steps 150 u/s (3.8 m/s), max lag 18 u (46 cm), off on lifts (`:696-715`); optional MP lift/train smoothing | look angles |
| OpenMW | animated node `Camera`, else `Head`, of the 1st-person skeleton (`camera.cpp:363-366`); position from the node, orientation from input yaw/pitch (`:110-129`) | no smoothing in camera code; physics position interpolated (below) | look |
| sinhonor (Dishonored recreation) | feet + eased eye height + the game's `camera_jnt` animation *offsets* (yaw-rotated) (`dis_motion/src/camera.rs`) | eye height exp. rate 12/s; step-up mantle offset blended out; landing spring k=120 d=22 | look (animations add small pitch/roll) |
| faith-runner, procedural | feet + eye height 1.66 m (crouch 1.08) (`controller.rs:2794`, `tuning.rs:367-368`) | eye height exp. 14/s (`controller.rs:2789`); step mesh offset at max(gap*10, 1 cm)/s (`:2772-2776`) | look input |
| faith-runner, ME body | animated `CameraJoint` bone, rotation = look + bone rotation (`rig.rs:188-198`); travel clips (vault, climb) are re-anchored so their camera sits on the gameplay eye (`driver.rs:1253-1270`) | no smoothing of the bone position seen | look |

Also in faith-runner: "swan neck": past 15 deg look-down the eye slides forward up to 35 cm and down 30 cm, time constant
~0.07 s (`look.rs:swan_neck_settings`, `SwanNeck::update`), so you see over your chest.

## 2. Head bob

| Game | Driver | Amplitude / frequency / roll | Start, stop |
|---|---|---|---|
| Quake 1 | horizontal speed, clock phase (`view.c:112-135`) | speed*0.02*(0.3+0.7 sin), cycle 0.6 s (1.7 Hz), clamp -7..+4 u; at 320 u/s about -6.5..+10 cm. Strafe roll 2 deg, full at 200 u/s | amplitude follows speed; phase never resets |
| Quake 3 | `bobCycle` advanced 0.4/ms running, 0.3 walking, 0.5 crouched (`bg_pmove.c:1360-1404`) | running: one arch per step every 0.32 s (3.1 Hz). Height speed*0.005, cap 6 u (4 cm at 320); pitch and alternating roll 0.002 deg*max(speed,200) (0.64 deg), x3 crouched; strafe roll 0.005*side speed (1.6 deg); run pitch 0.002*fwd | airborne: cycle frozen; still and <5 u/s: reset to 0 |
| Half-Life | horizontal speed | same shape as Quake; defaults scale 0.01, cycle 0.8 s (1.25 Hz), same clamps (about half Quake's height) (`view.cpp:1720-1722`) | on the ground only; holds last value airborne |
| OpenMW, **off by default** (`settings.lua:67-70`) | distance travelled; speed compressed s/(1+s/500) | step 90 u (1.29 m), height 3 u total (4.3 cm), roll 0.2 deg (`head_bobbing.lua`) | weight = min(smoothedSpeed/300,1), smoothed speed slews 300 u/s^2; ground weight ramps in/out 0.2 s |
| sinhonor | the game's additive head animations, by speed and direction; a user option | nod <0.4 deg, roll 1-3 deg strafing, 1 uu (~cm) sway sprinting (`NOTES.md` "Head bob") | walking state only; cross-fade 0.4 s; still in air |
| faith-runner procedural | phase at (1.2+0.2*speed) steps/s; amp ∝ sqrt(speed/sprint) | 4.5 cm vertical, 3 cm lateral, 0.9 deg roll; strafe lean 1.6 deg, turn lean 2 deg (`camera.rs` defaults) | gait weight exp. 8/s |
| faith-runner ME body | animation only; procedural bob, sway and tilt all set to 0 (`camera.rs:animation_driven`) | - | - |

## 3. Steps, crouch, landing
- Q3 landing: eye dips 8/16/24 u (20/41/61 cm) by fall class, down 0.15 s, back 0.3 s (`cg_event.c:537-558`, `cg_view.c`).
- HL: crouch takes 0.4 s on a spline (`pm_shared.c:2040-2048`, `TIME_TO_DUCK`); falls faster than 350 u/s punch the view roll
  (0.013 deg per u/s), decaying at (10 + half the size) deg/s (`pm_shared.c:2730-2740, 2817-2830`).
- OpenMW sneak: eye drops by game setting `i1stPersonSneakDelta`, applied instantly (`player.cpp:483-494`, `camera.cpp:310`);
  the value lives in the game data (not read).
- faith-runner landing: dip spring k=120 d=17, pitch spring k=110 d=16, plus shake (trauma^2) (`camera.rs`).

## 4. Ticks and look
- Q1/Q3/HL: view angles copied from the current input into the view every rendered frame (lines above).
- OpenMW: physics fixed 1/60 s (`physicssystem.cpp:92`), position lerped by the accumulator (`mtphysics.cpp:147-150`); the
  first-person position is recomputed at draw time to avoid a one-frame lag (`camera.cpp:117-126`).
- faith-runner: controller stepped with the frame dt, mouse delta applied that frame (`main.rs:606-690`). sinhonor: same
  (`main.rs:924-945`); only the lean camera runs on a fixed step with interpolation.

## 5. Arms / weapon (what lags or sways, never the eye)
- Q1: weapon at eye; moves with bob*0.4 forward + bob up. Its angle "lag" code subtracts the view angle from itself, so it
  is dead: the gun is locked to the view (`view.c:702-750`).
- HL: weapon follows bob (0.4 forward, full up) with small yaw/roll/pitch from bob (0.5/1/0.3 deg per unit).
- Q3: weapon angles bob with speed, idle drift (speed+40)*0.01*sin(t) deg, drops a quarter of the landing dip
  (`cg_weapons.c` CG_CalculateWeaponPosition).
- faith-runner procedural arms: trail fast looks, gain 1.6 on the per-frame delta (clamped), exp. 12/s (`viewmodel.rs:317-339`).
  ME body: arms rendered at 100 deg FOV vs world 90 (`me_viewmodel.rs`).
- OpenMW: arms are the first-person skeleton; neck bone turned by pitch x0.75 (x1 while aiming, returns at 0.5/s), so the
  camera rides the neck (`npcanimation.cpp:713-724`). Separate first-person FOV (default 60 both).

## 6. Acceleration and stopping (ground)

| Game | Constants | To full speed | To stop |
|---|---|---|---|
| QuakeWorld | max 320, accel 10, friction 4, stopspeed 100 (`sv_phys.c:45-51`, `pmove.c:319-420`); client walks at 200, run key x2 | ~0.13 s (my computation) | ~0.54 s from 320 |
| Quake 3 | speed 320, accel 10, friction 6, stopspeed 100 (`bg_pmove.c:34-47`, `g_main.c:142`) | ~0.16 s | ~0.36 s |
| Half-Life | server cvars not in the SDK: unconfirmed | unconfirmed | unconfirmed |
| OpenMW | default `smooth movement = false` (`settings-default.cfg:346`); optional smoothing forces the 1st-person player instant (`character.cpp:2064-2085`) | instant | instant (ground) |
| Dishonored (sinhonor fallbacks, not verified against the game) | run 400, sprint 600, accel 2000 uu/s^2, friction 8 (`dis_data/src/lib.rs:564-589`), braking decay 2x friction | ~0.2 s | ~0.22 s |
| faith-runner | speed curve 4 m/s at 0.4 s, 7.2 m/s at 7 s; braking 2*friction 8*0.5 (`locomotion.rs:23,285`) | momentum by design | ~0.5 s |

## 7. Modern statements
- **Mirror's Edge Catalyst** (DICE, animation director Söderholm; [ctrl500 archive](http://web.archive.org/web/20230326153435/https://ctrl500.com/developers-corner/mirrors-edge-catalyst-keeping-the-camera-in-your-face/)):
  easy to cause sickness by over-animating; the camera is kept "as still as possible" in running, crouching, sliding; bolder only
  for climbing, vaulting, fighting, and combat where the eye has a fixed point.
- **Mirror's Edge (2008)** ([VideoGamesBlogger, secondhand EA statement](https://www.videogamesblogger.com/2008/07/22/how-mirrors-edge-fights-motion-sickness.htm)):
  centre dot (idea from ballet spotting, can be turned off); head bob shown at GDC was removed: you see from her eyes, not her head.
- **Star Citizen** ([Kotaku on CIG's dev diary](https://kotaku.com/star-citizens-first-person-view-is-based-on-birds-1787021141);
  [GamersNexus, Sean Tracy](https://gamersnexus.net/gg/2627-sean-tracy-interview-p2-cpu-threads-character-tech-ai)): unified
  1st/3rd-person animation needed stabilisation imitating the vestibulo-ocular reflex: aim held on a distant point (eye
  stabilisation), then keep the head itself still like a bird does against body motion. Original CIG post not found.
- **Cyberpunk 2077**: an "additive camera motions" setting ([XAG 117](https://learn.microsoft.com/en-us/gaming/accessibility/xbox-accessibility-guidelines/117)).
- Unreal engine-grade warning about head-bone cameras, ARMA developer statement, KCD2: **unconfirmed** (none found).

## 8. Comfort guidance
- XAG 117 (link above): avoid camera shake, bobbing, motion blur, mouse blur or offer off; avoid repetitive side/up-down motion
  not core to play; adjustable FOV; let players disable automatic camera movement.
- [Game Accessibility Guidelines](https://gameaccessibilityguidelines.com/avoid-or-provide-option-to-disable-any-difference-between-controller-movement-and-camera-movement/):
  weapon/walk bob, motion blur, mouse smoothing, shake/tilt, view moved without input: avoid or make optional.
- [Oculus, Forsyth 2013](https://developers.meta.com/horizon/blog/vr-sickness-the-rift-and-how-game-developers-can-help/) (VR): avoid
  head bob, unprovoked view motion, orientation changes without input, FOV changes.
- [Meta rendering](https://developers.meta.com/horizon/resources/bp-rendering) (VR): latency <=20 ms; above 60 ms discomfort;
  variable lag worse than steady.
- [Diels & Howarth 2013](https://doi.org/10.1177/0018720812469046) (abstract; flat optic flow, fore-aft): sickness peaks at
  0.2-0.4 Hz oscillation. That is the band of a slow springy lag, well below step bob (1-3 Hz). (The band comparison is my inference.)
- Vection study ([abstract, doi 10.3390/e23050541](https://doi.org/10.3390/e23050541)): vertical viewpoint oscillation raises the
  felt self-motion with amplitude and frequency; it did not report a sickness-safe number.

## 9. What they share (inference from the above)
1. Yaw and pitch are the input, applied the same frame; never spring-filtered.
2. Horizontal eye position is rigidly the body's; no positional follow/lag on the eye in ordinary locomotion.
3. Only discontinuities are eased, and vertically: steps, crouch, landing (0.1-0.45 s, linear or fast exponential).
4. Bob is a small deterministic function of speed/distance or a hand-made small clip, gated on ground, often optional.
5. Sway lives in the weapon/arms.
6. Where a bone drives the camera, the animation is authored still or stabilised/anchored.

## Open
- Half-Life movement cvars; Dishonored shipped values; `i1stPersonSneakDelta` value; unit-to-cm for Quake/HL.
- "sinhonor" is github.com/Nacholmo/sinhonor, a kit reading data from the user's own install.
