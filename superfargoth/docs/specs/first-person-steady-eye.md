# First person: an eye of its own

Status: **chosen by the owner 2026-12-26** (`docs/reviews/sheet-first-person-2026-12-26.html`); slices 1 and 2 built; the eye (`camera.fp.own_eye`) passed
its look (FP-6, 2026-12-26) and is on in the game, the slider waits for FP-7. It replaces "Design" point 2 and the "One rhythm" / "Calmer" parts of [first-person-eye.md](first-person-eye.md); sneaking height,
screen edges and the first-person arms there stay. Bug: BG-529. Research: `../research/first-person-feel-2026-12-26.md`.

## Owner

2026-12-23: "terrible, very wobbly". 2026-12-26, walking in Balmora: "really jarring. vomit inducing, it feels like we're on an elastic band or
something", "I suppose it's because we try to make the transition with 3rd pov and get the two systems working together". Earlier: "nailing
first pov feel is extremely important". Page: `docs/reviews/sheet-first-person-2026-12-26.html`.

Answers, 2026-12-26: "good audit, that's exactly what I observed. the slider is what I meant, it should be in the middle by default. first person only for
changing direction. yes we see the legs like now. wider view around 10-15%. we should have a FOV slider too in the options."

FP-6, 2026-12-26: "yes, much better. I should have the slider to tweak the movement though. No feedback when I land from a jump too. The arms that pop up when we run are still
atrocious. Paradoxically, the animation from the third person view body is better, but we see the shoulder etc. In tight alleys we can see the shoulders when the hands reach for the
wall to brace." Straight changes of direction: yes. Wider view in a sprint: "yes at 0.15".

Owner 2026-12-26 on the first page: "Really the current issue with the 1st pov is the parasitic movements", "First audit properly", and "ideally I would offer something like a
slider between 2 and 4 with 3 in between" (2 still eye, 3 still eye with living hands, 4 Quake III's step).

## What is wrong (measured 2026-12-26)

`measure_what_the_view_adds` (`bevyrrowind/crates/mw_player_bevy/src/tests_fp_ride.rs`; `SCRIB_FP_CSV=<path>` writes every frame): the player on their real body with the game's values
(`ahead_least_m` 0.25, `travel` 0.35, `feel::mover_params()`), empty hands; all that is left once the drawn feet and the look are taken away. Flat ground; no slopes, stairs or fights.

| Asked | Added | Source (that part off alone) |
|---|---|---|
| look 20 / 50 / 90 degrees, standing | eye 11.5 / 28.7 / 53 cm aside, rotation 0; a thing 1 m away shifts 30.5 degrees for a look of 20, at 3 m 22.5 | the 0.39 m ahead of the feet (`ahead_least` + `forward`); without it 2.4 cm for the 20 |
| the mouse stops | slides on 1.4 to 4.2 cm (sword 5.5); arms trail up to 2.9 degrees | the body's yaw stays (`view_facing`), the head is aside, `steady_s` trails it |
| start of a run / sprint | 14 / 19 cm ahead, 8 / 9 cm down, 0.6 / 0.8 degrees, sprint 9.6 degrees of vertical field of view | running pose; `BodySway` 6 of the 14 cm; the angles are the feel layers' alone |
| stop of a run (feet: 31 cm, 0.16 s) | 9.3 cm back (1.2 s), 7.4 cm up (0.9 s) | the change to the standing pose, `back_s`; `BodySway` 1 of the 9 cm; the head itself goes 28 cm |
| right, left, right | 12.7 cm down and up; feet 40 cm off the line (ahead, back: 38) | the strafe pose; `advance_capped` turns the velocity at 1080 deg/s |
| look down 60 | 7 cm ahead, 3 cm down | `down_forward`, `down_drop`, on purpose |
| stand 10 s | 1 cm | the idle clip |

The body in third person (BG-630): after a run the head goes from 31 cm ahead of the feet to 16 behind in 0.23 s, then 23 cm forward while the feet stand; 13 of them with
`anim.body.lean` off. `LookAt` never runs on the player (`head_track.rs` writes NPCs only).

No part can be taken out alone: with the 0.39 m off, a stop takes the eye 28 cm back. The older tests of `Ride` still have the NPCs' springs (1.7 m to stop from a run).

Ruled out: the fixed tick (`sf_action_bevy/src/lib.rs` `interpolate`; the look is applied per frame) and motion blur (`comfort.rs:40`, read by nothing).

## Industry comparison

| Source, opened 2026-12-26 | Eye | Eased |
|---|---|---|
| [Quake](https://github.com/id-Software/Quake) `WinQuake/view.c:892-902`, `:961-979` (GPL) | origin + fixed height; angles are the input | upward steps only |
| [Quake III](https://github.com/id-Software/Quake-III-Arena) `cg_view.c:297-302`, `:393-403` (GPL) | origin + fixed height | steps 0.2 s, crouch 0.1 s, landing 0.15 + 0.3 s |
| [Half-Life SDK](https://github.com/ValveSoftware/halflife) `cl_dll/view.cpp` (not free: behaviour only) | origin + fixed height | upward steps |
| [OpenMW](https://gitlab.com/OpenMW/openmw) `camera.cpp:110-129`, `:363-366` | the camera node of the first-person skeleton | nothing; bob off by default |
| [Star Citizen](https://kotaku.com/star-citizens-first-person-view-is-based-on-birds-1787021141) | the shared body's head, as ours | had to steady eyes, then head: a bounce back at stops, sickness |
| [Xbox guideline 117](https://learn.microsoft.com/en-us/gaming/accessibility/xbox-accessibility-guidelines/117) | | bob, shake and sway can be turned off |

Shared by all that work: look in the same frame, no horizontal follow, only height is eased, sway in the hands.

## Reuse check

No crate needed: this is less code than today. Kept: `FeelRig` (landing dip, step clock), `EyeRig::sneak`, `EyeBody::standing` (a race's own head height), the
arms of their own (`ViewArms`), the velocity spring of `SpringParams` without `turn`, `Command::turn_with_view`. faith-runner (MIT) and sinhonor carry values
traced from commercial games: ideas only, no code or numbers. Quake III: numbers for comparison only.

## Design

1. **Eye.** Straight above the drawn root, at the upright body's own head height + `camera.fp.up_m`. Nothing horizontal is added, so a look turns on the
   spot. Height changes only by the ground (the mover's step spring, 0.08 s), sneaking and landing. The capsule keeps the eye off walls, so
   the eye's wall probe is not needed there.
2. **Moves that own the body** (climb, seat, knocked down, swim: those with an `eye_follow`) keep the head joint, blended over
   `camera.fp.follow_s`, as today.
3. **Steering.** With `Command::straight` (a bit beside `turn_with_view`, set with the new eye), the mover springs the velocity as a vector (`SpringParams::straight`:
   no `TurnRates` on the heading; half-lives 0.07 and 0.05 s stay), the body's yaw keeps its rate. It is in the command, so co-op agrees. Third person, lock-on and NPCs are untouched.
   Speed, jump, collision and hits stay shared.
4. **One slider** (`Guess` values, on the panel and in the settings). 0: nothing is added, the view does what the mouse and the feet do (stairs stay rounded). Middle: the step's sway, the
   trail behind the look and a share of the landing in the hands; the view gets a step of 6 mm and a landing dip of 0.24 m for the hardest fall, 6 cm for a plain jump. Full: Quake III's step in the view (28 mm, 0.44 degrees, a lean of 1.1
   degrees into a strafe, dip 0.48, 12 cm for a jump). The dips were 0.1 and 0.2 before FP-6: a quarter of that is 2.5 cm for a jump. The sprint's wider view is a number of its own (15 %, owner). Empty hands show in a sprint only.
5. **Own body** (the owner wants the legs as now): for the own camera alone the drawn body is moved back along the look until its neck is behind the eye;
   shadow, mirrors and other players keep the real place.

## As built

- Slice 1: `EyeRig::own` (`sf_camera/src/eye.rs`), `update_rig` (`sf_camera_bevy/src/lib.rs`), `FeelParams::still`, `tune` (`mw_player_bevy/src/camera_tune.rs`). The body
  is left out of these eyes unless a move with an `eye_follow` has them on the head; the arms do not slide onto its shoulders looking down (`fp_arms::closed`).
  `an_eye_of_its_own_adds_nothing` (`tests_fp_ride.rs`): 13 movements, eye 0.000 cm over the feet, view 0.0000 degrees over the look, reversals 0.000 cm off
  their line. Not in it: stairs, slopes, sneaking, fights.
- Slice 2: `camera.fp.motion` (0 to 1, middle by default, `Scope::Player`), `FeelParams::own_eye` (`sf_camera/src/feel.rs`), the hands' sway `FeelRig::hands` into
  `ArmsTrail.offset` (`mw_player_bevy/src/fp_feel.rs` `lag_arms`). Tests: `the_motion_slider_goes_from_a_still_eye_to_a_full_step`, `a_landing_is_felt_as_the_slider_says`.

## Slice 3: the own body for these eyes, legs and arms together (plan, no code; BG-644)

Why the shoulders show: the eye stands over the feet, a running body leans its head about 31 cm ahead of them, and whenever a hand is on a wall the arms take the body's pose where the
body stands (`first-person.ron` `body_while`, `view_arms.rs` `carry_pose`). Their open upper ends are then before the eye.

1. **One second rig, whole from the neck down.** `ViewArms` gets the outfit's meshes of role Body beside its arms and held items, on `OWN_VIEW_LAYER`; the real body goes to
   `RoleLayers::without_body` as today. No open shoulder is left: the sleeve meets the torso.
2. **Moved back along the look**, level, by what the drawn neck stands ahead of the eye, each frame, exact, no spring: the eye does not move, only this copy. The real body, its shadow,
   hits and what others see stay.
3. **The body's own arm animation.** The sprint's own strides for empty hands go from `first-person.ron`; the clips paired with attacks, draws and blocks stay. Free hands keep the slider's sway.
4. **A hand on a wall stays on it.** After the move back, two-bone IK takes the copy's hand to the same target; what the arm lacks in length is taken off the move back, so the neck
   comes forward only while the look is away from it.
5. One live switch `camera.fp.own_body`, on the panel: today's arms alone / the own body.

Known: looking down in a turn on the spot the feet slide over the ground, since the copy goes round the eye. To tell the owner.
Done when, headless over the 13 movements and a brace on a wall at the side and ahead: no upper arm or neck joint before the near plane at a level look, the bracing hand within 1 cm of its target.

## Slices

| | Deliverable | Done when |
|---|---|---|
| 1 | Points 1-3, own body not drawn, behind one live choice on the panel of `level-first-person`: today / still (slider at 0) | `measure_what_the_view_adds`: every case adds 0 but the stairs; a standing look moves the eye 0; a stop takes nothing back; a reversal stays within 1 cm of its line; third person's ticks are identical. Then the owner's look |
| 2 | Point 4 | the owner's look |
| 3 | Point 5 and the arms (BG-644), as planned above | as above; the owner's look |
| 4 | The head rig's springs (`steady_s`, `stride_s`, `soft_s`, `back_s`, `ahead_least_m`, `lag_max_m`) go, tagged | after the owner passed 1 and 2 |
