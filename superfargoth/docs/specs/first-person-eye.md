# First person on shared movement: eye, body, feel

Status: design 2026-12-16; **FE1, FE2 and FE4 written 2026-12-17, never compiled** (owner go the same day); FE0, FE3, FE5-FE7 not started. Adds to [first-person.md](first-person.md) (which parts are drawn, arms projection) and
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
- Morrowind's own first-person arm clips are loaded (`mw_graphs/src/source.rs:35`) but unused here: one skeleton, one clip set
  (first-person.md "Rules") stands.

## Open question (owner)

None before the look. After it: does sprint also need to build up over time, in both views (FE7)?
