# First person on shared movement: eye, body, feel

Status: design 2026-12-16; **FE1, FE2 and FE4 built and pushed 2026-12-17 (`e2b3e652`)**, looked at the same day: the clipping is gone, the feel is not there. **Next: "Round two" below (FR1-FR3)**; FE0, FE5-FE7 not started, FE3 is part of FR2. Adds to [first-person.md](first-person.md) (which parts are drawn, arms projection) and
replaces [camera.md](camera.md) "First person" **Eye** bullet (the baked camera track, never built). Research:
`../research/first-person-shared-movement-2026-12-16.md`; faith-runner study `../research/animation/02-faith-runner-animation.md`;
sinhonor (Dishonored) study `../research/animation/14-rust-rewrites-and-fp-melee.md` 1.2, camera code re-read 2026-12-16 at `d3071eb`.
Owner, 2026-12-16: every try so far "not convincing at all", the camera clips into the body, the movement is less satisfying than Mirror's
Edge; third person must keep the same logic. Reference: faith-runner (clean room: ideas only, no code, clip names or number tables).

## Why today's view fails (read in code, not measured)

| What the player sees | Cause |
|---|---|
| Camera inside neck, chest, shoulders | The eye is a fixed point 1.62 m above the feet and 0.12 m along the view (`sf_camera_bevy/src/lib.rs:131`, `:534`), for every race, sneaking, swimming, in every pose. The body leans and bobs through it. |
| Shoulder and arms swing across the view when strafing or backing up | The body faces where it walks. Only attacks and guards face the view (`sf_action/src/step.rs:731`). |
| Parts cut open close up | Near plane 0.1 m (`mw_exterior_bevy/src/exterior.rs:1198`). |
| Feels like a floating camera | No reaction to steps, landing, speed or turns; the arms' own projection is off by default (`sf_camera/src/comfort.rs:53`). |
| Less satisfying than Mirror's Edge | The player reaches full speed in ~0.2 s and stops about as fast (`mw_player_bevy/src/feel.rs:21`), tuned for a Souls-like third person. Nothing builds up, so nothing is earned or lost. |

## Rule: one simulation, two presentations

Movement, speeds, collisions, hit timing and clips stay shared. First person changes only (a) which way the body faces while it moves,
through a path that exists, and (b) the camera, the arms and sound. If the simulation's feel changes, it changes for both views.
Star Citizen is the one game found that states this approach; its known weak spots are tight spaces and strafing along walls.

## Design

1. **Body faces the view.** First person sets `LocomotionIntent.desired_facing` (`sf_controller` `MotionState::goals`) to the view yaw and
   the graph's `strafing` input, as lock-on does. The choice travels as `Command.face_view`, already in the command, so co-op agrees.
   Sprinting keeps facing the travel direction inside a forward cone. Standing still, feet stay planted until the view passes a limit,
   then the body turns in place.
2. **Eye rig.** Not the head bone (DICE tried it and dropped it), not a fixed point:
   - anchor = the drawn head joint's position, so race, sneak, swim, sit and mantle are right by construction;
   - height and sideways motion damped, with an amount per move (0 = steady, 1 = follows the head), kept as data;
   - offset forward out of the face, growing forward and down as the player looks down, so they look over the chest, not from inside it;
   - rotation from the player's view only. No head yaw, pitch or roll enters it;
   - last, the eye is kept clear of walls with the existing camera probe.
3. **The body keeps out of the eye.** Head, hair, neck and helmet hidden (exists). Near plane 0.1 m by default, smaller on steep
   look-down, as Improved Camera SE does below a pitch threshold (`ImprovedCameraSE.cpp`, `[NEARDISTANCE]`; MPL-2.0, idea only). A clip
   that still crosses the eye is handled by a spine pull-back, then a per-move look limit. Arms move to their own projection by default.
4. **Feel layers, all from simulation events, each with a strength down to 0:** landing dip by impact speed, step pulse on the foot-plant
   event together with its sound, small roll into turns and strafes, field of view widening with speed, a push on start and stop, arms that
   lag the view slightly. Bob stays off by default; centre dot available (both DICE comfort choices).
5. **The upper body follows the view's pitch** in first person, split over spine, chest and shoulders. Nothing does this today, so looking
   down at a rat still swings ahead. The blade sweep must use the same pitch on the fixed tick (`Command.view`), or the sword seen and the
   sword that hits disagree (`../research/animation/14-rust-rewrites-and-fp-melee.md` section 2).
6. **The blade stops on the world.** A swing that meets a wall is cut into a short recoil with a view kick and the surface's sound, in both
   views (Dishonored, through the sinhonor study). No melee rule for it found in our combat specs: a combat row, tested headless.
7. **Momentum, shared by both views, optional and last.** Keep the quick start up to a run. Above it, sprint speed builds over a
   short time and sharp turns or letting go cost it. It is a data curve in the player's movement profile with today's behaviour as one
   preset, so third-person combat feel can't regress silently. Needs the owner in both views. It may not be needed: sinhonor, after
   Dishonored, gets to speed quickly too and puts the feel in the camera, the arms and the landings. That is the closer model for a
   shared simulation, so 1-6 are judged first.

Not in scope: wall runs, climbs, slides (ROADMAP 3.1b, parked), leaning round corners (sinhonor has a good one: the head on a sprung lever,
stopped by walls; worth a row in the stealth lane). The rig above is what they would need.

## Proof without eyes: the intrusion meter

A headless test poses the real player body (every race and sex, several outfits) through each movement clip, puts the eye where the rig
would, and reports the nearest visible triangle in front of the near plane, over pitch -85..85 degrees. Printed per clip, today's eye
against the new one. It finds clipping before the owner does. It does not judge the look.

## Slices

| ID | Deliverable | Needs the owner? |
|---|---|---|
| FE0 | Intrusion meter on today's eye: which clips, races and angles clip | no |
| FE1 | Eye rig (2) + near plane and hiding (3), meter as its test | end look |
| FE2 | Body faces the view (1), strafe and turn in place; test: same commands give the same ticks with the camera absent | end look |
| FE3 | Arms projection on by default, held items and torch (FP-2c, FP-3) | end look |
| FE4 | Feel layers (4), each a slider on one panel | end look |
| FE5 | Upper body follows the view pitch, sweep included (5); test: the drawn blade and the swept blade agree at every pitch | end look |
| FE6 | Blade stops on the world (6), both views | end look |
| FE7 | Momentum curve (7), in both views, only if the look asks for it | **yes, tuned together** |

FE0-FE6 can be built headless and end in **one** look: one level with a slope, stairs, a narrow corridor, a low wall and a drop, and one
panel that switches old and new. FP-1, FP-1b and FP-2 are closed by that look instead of being checked alone.

## Known limits

- Morrowind's strafe and walk clips were made for third person; arms will look weaker than Mirror's Edge until better clips exist.
- Nobody publishes numbers for damping, dip or speed build-up; ours start as `Guess` and the owner tunes them.
- Morrowind's own first-person arm clips are converted (`mw_graphs/src/source.rs:35`) but nothing in the game is known to play them.
  "One skeleton, one clip set" (first-person.md "Rules") no longer holds for the arms: see "Round two".

## Round two: the feel (owner 2026-12-17)

Owner: "nailing first pov feel is extremely important", "we need to convey the vibe better". Seen missing: a low sneaking camera, the arms
when running fast and when drawing a weapon, a wider view or blurred edge at speed, a sign of being hurt or hidden. They could not tell
what landings, steps and turns were supposed to do: **a layer nobody notices counts as missing.** Third person stays as it is.

Values below were read in source: Doom 3 (GPL-3.0, `a9c49da5`, `neo/game/gamesys/SysCvar.cpp:233-259`, `Player.cpp`), Quake 3 (`dbe4ddb1`,
`cg_view.c`, `cg_local.h`), Jeheno's Godot controller (MIT, `7285087a`, `camera_script.gd`), Improved Camera SE NG (MPL-2.0, `2e441c19`).
Doom 3 units are taken as inches (0.0254 m), its run is 220 units/s = 5.6 m/s. They are starting points: the owner tunes by slider.

**FR1. Camera.** Every layer keeps its strength slider down to 0.

| Layer | Now | Start from | Source |
|---|---|---|---|
| Sneaking eye | follows the animated head only | eye at 0.47 of its standing height, time constant 0.12 s both ways; never through a ceiling or the body | Doom 3 68 -> 32 units; `Player.cpp:5970-5985` |
| Step | 1 cm down at 7 m/s | one bump per planted foot, locked to the drawn stride: 2.8 cm at 5.6 m/s, 0.44 deg pitch, 0.44 deg roll to the side of the planted foot, in proportion to speed | Doom 3 `bobup` 0.005, `bobpitch` / `bobroll` 0.002 |
| Lean | 1 deg into a strafe | 1.1 deg at 5.6 m/s sideways, 0.44 deg forward pitch into a run | Doom 3 `runroll` 0.005, `runpitch` 0.002 |
| Start of a move | 4 cm | one pitch kick, up to 2 deg, 0.19 s in and 0.19 s out | Jeheno `:150-170` |
| Landing | 12 cm on the hardest | down in 0.15 s, back in 0.30 s; depth in four bands 0.20 / 0.41 / 0.61 / 0.81 m by impact, held above the ground and the body; the arms take 25 % of it | Doom 3 `Player.cpp:4651-4690`; Quake 3 `cg_local.h:46` |
| Stairs (**dropped 2026-12-17**: the body already smooths a step, 0.08 s; smoothing the eye further sinks it into the drawn neck going up) | not smoothed apart | a step's height bled off over 0.2 s, steps add up, at most two steps | Quake 3 `cg_view.c:296`; Doom 3 `:4786-4808` |
| Wider view | 8 % at 7 m/s | 90 -> 100 deg vertical, so tan ratio 1.19, over 0.2 s, only from a run up | Jeheno `:17-28` |
| Idle | still | a slow drift of a few hundredths of a degree | Doom 3 `:7096-7138` |

Step and idle motion make some players sick: one master strength for camera motion in the options, next to the centre dot
([XAG 117](https://learn.microsoft.com/en-us/gaming/accessibility/xbox-accessibility-guidelines/117): bob, shake, sway and blur can be turned off).

Built 2026-12-17: every row but **stairs** and **idle** (open), with the master strength `camera.fp.feel.strength`. Owner, same day: sneaking height right, landing
strength fine, wider view good but late, an arm cut the view on a very high landing. So the view widens from the sprint's first frame, not by speed (a plain run
gets a fifth), and a landing's dip stops before the near plane touches an arm. Still to do: the preset choice on the panel.

**One rhythm** (owner 2026-12-17: the view is "syncopated"; built the same day). The eye followed a quarter of the drawn head's height and side motion
and all of its motion ahead (18 cm a step at a run), and that joint snaps. Now `sf_camera/src/stride.rs` runs an even clock, locked to the drawn feet
on average (`camera.fp.feel.step_lock_s`); the step is `sin^2` of it in height and pitch, `sin` in roll. While the body strides the eye takes from the head
its mean over one whole stride, and the furthest it leans ahead in one (`camera.fp.stride_s`, `soft_s`, `back_s`). Moves with their own `eye_follow` keep the head itself.
**Walls.** The eye's own probe is small (`camera.fp.wall_radius_m`) and the near plane comes closer before a wall (`wall_near_m`, `wall_soon_m`). An eye
held back through its own chest does not draw its body (`CameraPose::in_body`, `RoleLayers::without_body`; shadow and other views keep it). A low eye no
longer rises through what is above it. Open: the same rule in rolls, with the legs still drawn (owner 2026-12-17).

**Calmer, and no pull back at a stop** (BG-529, owner 2026-12-23: "terrible, very wobbly"; built the same day, not seen). `camera.fp.feel.travel`
scales the step, the rolls, the lean, the nod, the push and the run's share of the wider view; landings, the sprint's width and sneaking keep theirs.
`camera.fp.ahead_least_m`: the eye goes by a head at least this far ahead of the feet, so the lean of a run, gone at a stop, takes nothing back. Chosen over
moving the drawn body back under the eye: no chest can come into view and nothing else moves. Both are neutral in the framework; the game sets 0.35 and 0.25 (`bevyrrowind/base/records/tunables.ron`, measured there), waiting for the owner's look.

**FR2. Arms** (owner 2026-12-17: "the industry standard version"). First person has its own arms and its own animations, as Avowed
(["a whole completely different set of animations"](https://www.cgmagonline.com/interviews/avowed-first-third-person/), its shadows still from the
third-person body), Cyberpunk 2077 (own player skeleton, [modding wiki](https://wiki.redmodding.org/cyberpunk-2077-modding/for-mod-creators-theory/references-lists-and-overviews/cheat-sheet-rigs-and-animations))
and Unreal's [First Person Rendering](https://dev.epicgames.com/documentation/en-us/unreal-engine/first-person-rendering) with its world-space copy. Presentation only: the shared simulation
still owns timing, reach and hits; a first-person clip is stretched to the shared move's windup, hit and end.
- **One pair, always on in first person.** The body's own arms are never drawn to their owner there; they stay for the shadow, the traced
  scene, third person and other players. Legs and chest stay the real body's. Nothing is swapped by state, so nothing can pop.
- **Local to the owner's screen** (owner 2026-12-17, co-op). The arms, their pose and their weapon copy are made only for the body the
  local camera looks out of; they are never replicated and no other camera draws them. Another player sees the world body with its own
  arms and weapon, in either view, and a view switch changes nothing on it. Headless tests: (1) a second camera looking at a body whose
  owner is in first person draws its arms and weapon and none of the first-person ones, before, during and after a view switch; (2) the
  same commands in first and third person give the same world-body pose, apart from the body facing the view, which is in the command.
- **Two sources of pose, blended on the same arms:** the first-person clips for idle, walk, run, sprint, sneak, jump, draw, put away, fight,
  block, cast, torch; the real body's arm pose, carried over to the same arms, for what has no first-person clip or touches the world:
  climbing, sitting, carrying, using a thing, being knocked down. Which source a move takes is data, in a file.
- Where the arms meet the body looking down: the shoulder must not show a gap or a second sleeve.
- Clips are named in a file, so better ones replace them one at a time.
- **Clips:** Morrowind's own first-person set first. Look in the real data which groups it has (idle, run, each weapon class, draw, cast)
  before building on it. Where it has none, a pose driven by the stride phase: fists low and forward, swinging in turn into view. Which
  clip and which states are data, in a file.
- **Checked in the real file** (2026-12-17, text keys of `meshes/xbase_anim.1st.kf` in Morrowind.bsa; beasts have their own,
  `xbase_animkna.1st.kf`, keys not read): idle, walk, run, sneak, turn (all directions) and jump for empty hands, one-handed, two-handed close,
  two-handed wide and fists; draw / swing / put away for each melee class and fists; bow, crossbow, thrown, shield block, torch, pick and
  probe, spell casts; hits, knockdown. **No sprint** (the run, faster, with the stride pose on top) and no landing. The bake already
  converts this set and the actor recipe already names its skeleton and graph (`mw_actors/src/source.rs:488`); nothing was found that
  spawns it in play.
- Drawn with the existing arms projection (FP-2b, off today), on by default; the arms trail the view (FE4) and take the landing share.
- Race, sex, gloves and sleeves as worn; held weapon and torch in the first-person hands. Shadows stay the body's.

- **As built, first piece** (2026-12-17, not seen by the owner): the arms are an entity of their own (`sf_character_bevy` `view_arms`), on a render layer
  only the owner's camera carries; the body's head, arms and held items are on one every other camera of its world carries, and on the
  shadow layer. Every joint is the body's for now (no first-person clips yet). Looking down, the arms' own projection gives way to the
  world's (`camera.fp.arms_close_*`). The body leans in both views. Switch: `camera.fp.arms`.
- **As built, second piece** (2026-12-17, not seen by the owner): moving about (idle to sprint, turn, jump, fall, landing) plays the first-person
  clips, their camera joint at the eye and turned with the view, in step with the body's feet; every other move, a lit torch, a carried or
  used thing keeps the body's pose. Which is which, and the run and sprint poses over the clips, are in `animation/first-person.ron` (`motion`).
  Morrowind's empty hands hang out of view, so a sprint plays the fists' clips, swung with the stride and turned outward (`apart`); at any other pace they stay out of view (owner 2026-12-23).
- **As built, third piece** (2026-12-17, not seen by the owner): a draw, a put-away, an attack and a guard with a shield play the held weapon's
  first-person clip, stretched so the events both clips have fall together (`motion.moves` in the same file). Any other move keeps the body's
  pose. A weapon changed mid-move shows its own clips after it. The torch's arm is the clip's; its flame is still on the body's torch.

**FR3. Screen edges**, quiet and off in the centre, each with a strength in the options: a soft radial blur at the edge from a sprint up; dark
red at the edge on a hit, from the side it came from, staying faintly at low health; a dark, slightly desaturated edge when sneaking
and unseen, which lifts as someone notices. Hidden reads the same awareness the AI uses (`sf_ai::player_detection`), never a guess of its
own. No shipped source with values was read for these: all of them start as `Guess`. Both views, except the speed blur.

Order: FR1, FR2, FR3, then one look at all of it (owner 2026-12-17: one build, one sitting). All in `level-first-person`, on the same panel, the new set against today's (`e2b3e652`).

## Screen edges (FR3, as built 2026-12-17, not seen by the owner yet)
- **Pass:** `sf_screen_edges_bevy`, `ScreenEdges` on a camera: Bevy's `FullscreenMaterial`, after tonemapping and CAS, so outside every temporal history and exposure; the HUD's camera comes later. Nothing to draw: not extracted, no pass.
- **When:** `sf_camera::edges` (`EdgeRig`, pure; `camera.edges.*`, all `Guess`). Linear ramps end at exactly 0. A blow is kept as a world direction, so its red turns with the view; harm without a side adds up into a ring and slow harm shows nothing.
- **Host:** `mw_player_bevy/src/screen_edges.rs`. Weapon hits from `HitLanded`; magic from the sheet's health changes with cause `Effect`, no side. No fall damage exists to show.
- **Hidden:** who has a concern about the player counts with their awareness; anyone else who sees the player counts as having noticed (their awareness is capped at 0). Someone whose directives have them follow or escort the player (and who is not hostile) is no onlooker.
- Three options rows (`ui/options.ron`), level `screen-edges`, check FR-1.

## Open question (owner)

None before the look. After it: does sprint also need to build up over time, in both views (FE7)?
