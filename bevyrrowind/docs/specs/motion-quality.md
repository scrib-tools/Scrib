# Motion quality: pose-first generation, judging and review (MQ)

Status: spec 2026-12-02; revised the same day after owner review (combat is not the priority: the first spike is the
bed chain MQ20, combat MQ12 waits; decisions 7-8). Building MQ10a/MQ10b core. Replaces the same-day draft (never committed), which treated quality as a
filtering problem; kept slice IDs keep their meaning (MQ1-MQ8), new ones start at MQ9. Parent:
[motion-generation.md](motion-generation.md) (MG, the clip factory). Related:
[combat-clips.md](combat-clips.md), [first-person.md](../../../superfargoth/docs/specs/first-person.md),
[animation.md](../../../superfargoth/docs/specs/animation.md) "Key-pose sequences",
[animation-style.md](../../../superfargoth/docs/specs/animation-style.md), lane roadmap
[anim.md](../../../docs/roadmaps/anim.md). Research: [motionbricks](../../../docs/research/anim-2026-11-26/motionbricks.md),
[combat-anim-generation](../research/combat-anim-generation-2026-11-05.md),
[17-autograde](../../../superfargoth/docs/research/animation/17-autograde-2026-11-12.md),
[20-ai-anim-eval](../../../superfargoth/docs/research/animation/20-ai-anim-eval-2026-11-12.md).
Tools: scrib-motiongen (Python, offline), `clip-preview`, scene `level-sparring`.
Tags: [V] checked today in the code, a repo doc or the linked page; [I] inference, not measured.

<!-- agent-summary -->
> **Agent summary (2026-12-02).** Goal: animation for every action, in thousands of variants, good in third and first
> person, combat included, with no mocap pack and without the owner watching every take. The draft plan added judges
> and generator fine-tuning; the data says the limit is what gets generated, not how it is filtered (11 % keeps; the
> verdict follows the recipe, not the take; Kimodo sword swings reach 4 m/s at the wrist against 10 in mocap).
> So MQ changes the unit of authoring from **takes** to **key poses**: a move is 3-6 key poses with intent numbers,
> a generator fills the motion between them (MotionBricks, with `PoseSeq` and Kimodo keyframes as A/B arms), and the
> bake retimes the phases onto the sheet. Poses are judged as stills (seconds, and mostly by asserts); clips are
> reviewed only where poses passed. First person keeps one skeleton and one clip set, and gains an eye-camera judge,
> an eye-camera review view and arm key poses set in camera space. Judges, recipe triage and review sampling make up
> the rest. Learned critics, community review and generator fine-tuning are parked with re-open conditions.
> Two further generators are listed as candidates for bipeds and creatures (UniMate, motionbricks-anything), each
> with a one-day evaluation slice and a licence question.
> **The plan hangs on one spike (MQ20, owner 2026-12-02: combat is not the priority): sit on a bed edge, lie down,
> get up, from key poses through MotionBricks. If it cannot beat the Kimodo bed takes (AN30a), re-plan.** Combat (MQ12)
> comes later on the same tools; Morrowind's clips are a stopgap and combat code takes its timing from clip data.
> Read "Goal", "Pose-first generation", then your slice (table at the end). Owner decisions: "Open questions".
<!-- /agent-summary -->

## Pipeline at a glance (who does what, when; owner session 2026-12-02 night)

All generation is **offline, before the game runs**: no model runs in the game, at cell load or at runtime
(runtime generation is Open question 5, measurement only, MQ16).

| Step | Who / what | When | Today | Target |
|---|---|---|---|---|
| 1. Recipe: action, hubs, furniture data, prompt | data file (`recipes/*.toml`), written by an agent or the owner | once per action | same | same |
| 2. Raw motion and pose sources | Kimodo (text to motion) on the dev GPU | offline | same | + UniMate if MQ17 passes |
| 3. Key poses | `motiongen poses`: a Kimodo frame + fit | offline | MQ22 built: `furniture`, `at` (spot), `contacts` and family rules; the fit keeps the body out of the furniture and on its contacts. The MQ20/BG-180 hand-typed poses stay as the A arm | same; furniture data from the game's own slot frames later |
| 4. Motion between poses | MotionBricks (`motiongen link`), ~0.5 s of GPU per take | offline | same | same |
| 5. Numeric checks | scripts: penetration, slide, hub error, posture (AG1, MQ1, MQ11) | offline | built, advisory | per-family profiles |
| 6. Model-based checks | MotionCritic (MQ3), physics tracker (MQ2), VLM (MQ4) | offline | **none built** (MQ3 parked, MQ2 later, MQ4 Open question 4) | owner decides |
| 7. Look review | the owner: stills sheet, clip browser, live scene | per batch | clip browser; the agent picked the bed/chair takes by step 5 numbers | MQ13 stills, MQ6 live-scene review + trust by recipe; **no agent judges** |
| 8. Kept take -> clip list | `sources.ron` row | on keep | **typed by an agent** | MG9: the keep writes the row |
| 9. Bake | `bevyrrowind bake`: retarget to the game skeleton, cook to the game format | one-time step before play (dev: hot re-bake on save, MQ21) | same | own small binary (BG-183) |
| 10. Play | animation graph plays baked clips, joins pieces on hub poses; runtime IK only for feet, pelvis fit, hand contacts | in game | same | same |

An agent's place in the target pipeline is steps 1 and tool fixes, like a technical animator; never steps 3, 7 or 8.

## Goal

**Owner 2026-12-03 (after ANIM-19 failed on foot slide), three hard rules:**

1. **Never any foot sliding.** An invariant the system enforces, not a score: every clip starts and ends on a named
   hub pose and every character idles on those hubs (no blend between clips that don't share one); the bake cleans
   contacts (foot locked by IK over each contact window, jitter smoothed) and rejects a clip that still slides; the
   runtime keeps planted feet locked through blends as a safety net only. Covers locomotion starts, stops and turns too.
2. **Furniture is used as in Rockstar's and CD Projekt's games.** The NPC walks to an entry point of the furniture
   (position + facing), arrives on its mark, enters with a clip that starts on the standing hub and steps if it must,
   loops, exits. No slide to the mark, no slide inside the enter.
3. **Endless variety, free, local, no agent in the loop.** A recipe (data) goes through generate, clean-up, automatic
   gates and pick to a written clip row with one command on the owner's machine; many variants per action, picked at
   random in game; the owner reviews only where taste decides.

Every action in the world is animated, in many variants (activity, profession, body style), chains without pops, and
reads well from both cameras. Quality is the owner's taste; owner time cannot scale to thousands of takes.

- Raise what the generators produce, so most of what reaches review is keepable.
- Machines judge everything that has a number (physics, contacts, pose intent, timing, framing).
- The owner judges stills first and motion second, and only where taste decides.

Success measures (printed by every batch, no pass/fail, tests rule): keep rate of ungated takes per recipe; owner
minutes per accepted clip; for combat, wrist peak speed and hold length per phase against the sheet, and owner A/B
wins against the current clip in `level-sparring`, both views; hub error at piece ends.

Non-goals: shipping model weights; a second first-person rig or clip set (first-person.md rejects technique A);
judging rendering from pixels (owner rule 2026-11-01, see Open questions); runtime generation as a deliverable
(one measurement spike only, MQ16).

## Today (read from the repos 2026-12-02)

- **Keep rate.** 175 rated loco takes: 106 reject, 49 maybe, 20 keep (17 [V]). The label follows the prompt group:
  path-forced walk cycles 16 of 18 rejected, free walk cycles 1 of 6; a leave-one-group-out model on 16 metrics
  scores AUC 0.54 (chance). Ranking takes inside a bad recipe is wasted effort.
- **Review cost.** ~2 h per 200 takes, ~35 s each (anim roadmap decision 8).
- **Combat.** MG-C0: Kimodo sword swings "not usable": wrist peak ~4 m/s against ~10 in mocap, windup barely above
  the shoulder, hand keys missed by ~0.7 m. Kimodo has no weapon and regresses fast moves to the mean. Shipping
  state: Morrowind's own swings as sheet moves with per-phase `TimeWarp` and additive accents (AN33, AN34, C4),
  nine missing moves as eased key-pose `PoseSeq` clips (AN36, AN37). Owner 2026-12-02: combat animation is terrible.
- **First person.** One skeleton, one clip set: the eye shows the world body's arms (first-person.md, FP-1..FP-2b
  built; FP-6 override clips planned, optional). No clip has ever been generated, judged or picked from the eye.
- **MotionBricks.** `motiongen link` (MG8) makes hub-to-hub pieces: ends exact by construction (0.0 deg / 0.0 cm),
  slide p95 13-19 cm/s, 4.8-9.1 ms per segment on the RTX 4060 [V repo measurements]. It takes poses, not text: 4
  context frames, 1-4 target frames, 6-16 tokens of 4 frames (0.6-1.93 s at 30 Hz), longer pieces by chaining.
  It predicts 30 joints; fingers are not predicted and raw wrists miss targets by 29-53 deg, so MG8b slerps wrists
  and fingers from pose to pose. Style comes entirely from the poses given (its "Combat" preset is a BONES sample
  pose, evaluation-only: never usable). Published material shows navigation and object and scene interaction; no
  combat demo was found [V model page, project page].
- **Known gate blind spot.** AN30a: all 16 lying takes passed, elbows under the floor in 14.

## Decisions

0. **The hub is the idle** (owner 2026-12-03, BG-192). Every character's unarmed standing idle is a generated loop on
   the `stand.idle` hub (`loco.stand.cycle`), and its fidgets (Morrowind's numbering, fired by AI wander and greetings)
   are generated actions on the same hub (`idle.fidget.<n>`, data). Open world: any NPC may run any action, so there is
   no "NPC that plays generated actions". Morrowind's `Idle` and `Idle<n>` stay as the fallback without the library and
   in the Classic preset. Measured: actions now start and end 0.1-4.5 cm per foot from the idle (11-19 cm before).

1. **No packs** (owner 2026-11-25, anim roadmap decision 1; repeated 2026-12-02: "mocap pack is no"). The research
   note's MG-C1/MG-C2 (buy a sword pack) is dead.
2. **Generated motion covers combat and first person** (owner 2026-12-02). This narrows anim roadmap decision 9
   ("combat on Morrowind clips; Kimodo combat rejected"): Morrowind clips stay the fallback layer of every slot
   (`ClipFallback::Clip`, combat-clips.md) and a generated piece takes a slot only by an owner A/B win.
3. **Pose-first.** New families (combat, reactions, first-person arms, any piece Kimodo's text route fails twice) are
   authored as key poses and in-betweened. Text-to-motion stays for what it does well: long ambient loops, locomotion
   cycles, and as a source of frames to mine poses from.
4. **Recipes are judged before takes** (17's finding). A recipe that fails its first seeds stops generating.
5. **One skeleton, one clip set stays** (first-person.md rule). First-person work is judging, review and arm key
   poses; override clips go through the planned FP-6 seam, never a second rig.
6. **The generator is not retrained in this spec.** Reasons and re-open conditions under "Parked".
7. **Morrowind clips are a stopgap; code adapts to clip sets** (owner 2026-12-02: "Morrowind animations are awful and
   will be removed as soon as we have better alternatives"). Combat is not the current priority. When it comes, the
   attack timing (`mw_combat/src/windows.rs`, built on Morrowind's text keys and its strike + follow-through split)
   is read from the clip set's own named keys as data, Morrowind's keys being one parser; a generated set never
   imitates Morrowind's key layout. Any future set (ours or another developer's) plugs in without code changes.
8. **The first spike is an ambient chain, not combat** (owner 2026-12-02). MQ20: `sit.bed_edge` -> `lie.bed` ->
   `sit.bed_edge` from key poses through chained MotionBricks segments. It tests the same thing MQ12 would (can the
   generator move well between pushed poses) on a family the capability scene (MQ19) needs, where Kimodo's text route
   already failed (AN30a: elbows under the floor in 14 of 16). MQ10a/MQ10b core is built first as its tool, not as
   scratch scripts: the same code serves every family after it.

## Canonical technique

Pose-to-pose animation: the animator fixes the key poses (anticipation, contact, follow-through, settle), then
breakdowns and in-betweens are filled, then timing is adjusted on a chart. Games: Overgrowth builds moves from a few
keyed poses with eased interpolation (Rosen, GDC 2014; already our `PoseSeq`); learned in-betweening fills between
keys with plausible body mechanics (Ubisoft La Forge, Harvey et al. 2020; MotionBricks 2026). Combat timing is
designed on a frame sheet and clips are retimed to it (anim roadmap decision 9; our `TimeWarp`). Quality control on
the mocap side stays: structural checks first, then a human pick among takes (17, 20 §4).

## Industry comparison

| Who | What they do | Us |
|---|---|---|
| Overgrowth (Rosen 2014) | 2-5 key poses per move, eased curves, procedural root | match (`PoseSeq`, AN36); arm B of the spike |
| Ubisoft La Forge in-betweening; NVIDIA MotionBricks UE5 demo | learned motion between given poses, at runtime | adopt offline (MQ10); runtime is an open question (MQ16) |
| Cascadeur | key poses + physics-assisted in-betweens and posing aids | match the idea; ours is numeric (asserts, IK targets), no editor |
| AAA melee (FromSoftware, Ubisoft, Bethesda) | mocap, then heavy keying to a frame sheet | differ: no mocap (decision 1); same sheet-first timing |
| First-person melee (Dark Messiah, Dying Light, KCD) | full body, clips framed and tuned from the eye | match the framing step (MQ14, MQ15); differ: no separate clip set |
| OpenT2M, PHUMA, FARM | drop generated clips a simulated tracker cannot follow | spike only (MQ2), flat ground |
| UniMate (SIGGRAPH Asia 2026) | text + a rigged asset -> motion on that rig, any topology, with keyframe in-betweening | candidate (MQ17), blocked on licence |
| motionbricks-anything (unofficial fork) | trains MotionBricks-style models for creatures, plays them in Godot | candidate (MQ18), early |
| HY-Motion 1.0, MotionRFT / EasyTune | tune the generator on preferences or rewards | parked (see "Parked") |
| Mocap dailies (circle take) | gates, compare, pick | match (AG1, AG2, AN10) |

No public description was found of a pose-first, in-betweened combat library in a shipped game (not proof).

## Pose-first generation

### Key poses (MQ10a)

A **key pose** is one full-body frame on SOMA-77 plus its intent. Hubs (AN43) are key poses that pieces may start or
end on; other key poses live inside a move. One file, `recipes/poses.toml` in scrib-motiongen, beside `hubs.toml`
and in the same shape (proposed format):

```toml
[[pose]]
id     = "sword1h.light1.windup"
from   = "clip:gen2/atk.light.sword.1/act/atk.light.sword.1.ground.03.bvh#14"  # or "hub:<id>" or "pose:<id>"
ik     = { hand_r = { height = 1.85, side = 0.45, forward = -0.10 } }  # two-bone IK, character frame, metres
joints = [["Chest", [0, -35, 0]], ["RightHand", [0, 0, 40]]]            # local XYZ degrees after the base, as PoseSeq
assert = { hand_r_height = [1.75, 2.00], chest_yaw = [-45, -25], com_over_support = true }
```

- **Source is always a frame of our own take** (the hub rule: never hand-typed angles for the whole body), then
  **pushed**: IK targets for hands and feet and a few joint offsets move it to its extreme. This is where the windup
  goes above the shoulder and where the blade plane is set (wrist rotation is authored, then slerped: the control
  Kimodo lacks).
- **Never** a MotionBricks or BONES sample frame (evaluation-only licence; the worker already refuses them). Poses
  derived from Morrowind clips are an owner question (Open questions 2); until answered they are not used.
- **Pose mining.** `motiongen mine <dir> --assert <pose id>` (new) scans kept and rejected takes alike for the frames
  that score best on a pose's asserts and prints the top N as candidates. A rejected take often holds one good
  frame. Kimodo "hold a pose" prompts (short, static) are a second source.
- **Asserts are the pose's judge.** Numeric ranges in the character frame: effector heights and offsets, torso twist
  and lean, stance width, centre of mass over the support polygon, weapon tip direction (from the wrist frame and
  the grip table, MG7b), lowest joint above the floor. Printed per pose; a failed assert is a flag, not a verdict.
- **Variants** are pose jitter inside the assert ranges (seeded), mirrored poses (`mirror_candidate` rule), and
  style hubs (`ready.sword_1h@old`), so variety is data, not new prompts.

### Pieces from poses (MQ10b)

A new table in link recipes; `[[link]]` stays the two-pose case of it (proposed format):

```toml
[[pose_piece]]
id   = "atk.sword1h.light1"
keys = [
  { pose = "hub:ready.sword_1h",          name = "Start" },
  { pose = "pose:sword1h.light1.windup",  name = "Max Attack",   tokens = 6, hold_s = 0.07 },
  { pose = "pose:sword1h.light1.contact", name = "Hit",          tokens = 6, through = true },
  { pose = "pose:sword1h.light1.follow",  name = "Follow Start", tokens = 6 },
  { pose = "hub:ready.sword_1h",          name = "Follow Stop",  tokens = [8, 14] },
]
seconds = [0.30, 0.25, 0.20, 0.45]   # target length per segment after retime; default from the sheet
hands   = "slerp"                    # MG8b: wrists and fingers pose to pose
variants = 4
```

- **Worker.** One chained MotionBricks generation per segment (context = last 4 output frames, the duplicated first
  frame dropped, as the research note's "Chaining"); endpoint correction on, so every key is exact. Output: one
  SOMA-77 BVH + `.prov.json` listing the key frames by name.
- **Through-keys.** A static key (windup, ready) is given as 4 identical frames. A key the body must pass at speed
  (contact) cannot be: `through = true` builds its 4 target frames by stepping from the key toward the next key.
  How MotionBricks behaves with 1 against 4 target frames, and with synthesized frames, is unmeasured: MQ12 prints
  it [I].
- **Timing.** The shortest segment MotionBricks makes is 0.6 s; a Morrowind strike phase is 0.20-0.40 s
  (combat-clips.md [V]). So segments are generated at their natural length and **retimed at the cook** onto
  `seconds` (`ClipRules.retime`, AN33b: piecewise retime onto reference keys), then driven at runtime by the sheet's
  `TimeWarp` phases and accents (AN34) exactly like the Morrowind clips. Key names are Morrowind's text-key names so
  the windows path (`mw_combat::windows`) reads a generated piece like a native one (confirm against the code at
  build). `hold_s` repeats the key frame: holds are authored, never hoped for.
- **Root.** Pieces are generated in place or with `placement` offsets per key; attack travel stays the `Warp`
  owner's step-in at runtime (anim roadmap decision 9).
- **A/B arms on the same keys** (the AN44 pattern): **A** MotionBricks chain; **B** `PoseSeq` eased slerp (built,
  free, exact timing, no body mechanics between keys); **C** Kimodo with the keys as full-body keyframe constraints
  at their times (AN44a; timing direct, keys soft: 1-8 cm, 10-50 deg). The cheapest arm that wins the owner A/B is
  the family's generator; arms can differ per family.

### What this buys

- The owner's taste enters at the pose, where a look takes seconds, and one accepted pose set yields every variant.
- Combat's missing ingredients become data: the windup extreme and the blade plane are pose fields, the hold is
  `hold_s`, the snap is `seconds`.
- Every piece ends on a hub, so chains (light1 -> light2, attack -> guard) are hub links like the interaction
  families.

### What can break it (the spike answers each)

| Risk | Signal | Fallback |
|---|---|---|
| MotionBricks cannot move between combat poses (outside its training set) | arm A slides, floats or wanders; owner rejects | arm B or C; more keys per move |
| Retime of 2-3x looks wrong | wrist speed reaches the target but the body lags or pops | generate with single-token-count segments; put more of the speed in `TimeWarp`; add a breakdown key |
| Wrist slerp looks robotic on swings | owner note; wrist angular speed spikes | add a wrist-only breakdown key; ease per segment |
| Pushed poses look broken (IK overreach, balance) | pose asserts fail; stills rejected | smaller pushes; mine more frames |

## Candidate generators beyond Kimodo and MotionBricks (owner 2026-12-02)

Two projects the owner asked to add, for bipeds and for creatures (Morrowind's creatures and beast races have no
generated motion at all today; beast legs are an open check in MG). Both were read from their repo pages only;
nothing was installed or run.

**UniMate** (Mou et al., SIGGRAPH Asia 2026, arXiv 2609.05415) [V repo page]

- What: text-to-animation on a **given rig** with no per-skeleton retraining: input is a prompt plus a rigged asset
  (GLB, glTF, FBX through its `rig_preprocess` tool); output `.npy` motion and animated GLB/FBX. Also keyframe
  in-betweening, text-guided editing with chosen joints held, and prompt chaining. Stated range: bipeds, quadrupeds,
  birds, marine, insects, snakes, rigid articulated objects.
- Why it matters here: it could generate **directly on the Morrowind rigs** (humanoid, beast, creature), skipping the
  SOMA retarget, and its in-betweening mode is a fourth arm for pose pieces (arm D) on any skeleton.
- Limits: the authors call it "an early step" where many motions and skeletons still fail; trained on 13,769 clips
  over 7,430 skeletons (UniML3D: Mixamo, Objaverse-XL, Truebones ZOO), far smaller per skeleton than Kimodo's human
  set, so expect lower biped quality than Kimodo [I]; prompts work best in its caption style.
- **Licence blocker:** code MIT, **checkpoints CC BY-NC 4.0**, training data under Mixamo, Objaverse and Truebones
  terms. Whether outputs of a non-commercial checkpoint may ship in a GPL project is an owner question (Open
  questions 6). Until answered: evaluation only, `private_only`, like every generated clip.

**motionbricks-anything** (laughtt, unofficial fork of NVlabs/motionbricks) [V repo page]

- What: a `creatures/` folder that **trains** MotionBricks-style models for animals and plays them live in Godot;
  ships a spider model; a husky model is trained by the user. The fork states no separate licence for its
  additions (`creatures/NOTICE`); upstream stays Apache-2.0.
- Why it matters here: it is the only training code for the MotionBricks architecture seen so far (NVIDIA ships
  none). If it holds up, a per-creature in-betweener gives creatures the same pose-first and hub pipeline as
  bipeds, and it is the first concrete path to runtime creature locomotion.
- Limits: 3 commits, 2 stars, no release, prebuilt Godot binaries "coming soon"; the page does not say what
  training data a creature needs, how much, or on what hardware. The Godot extension is of no direct use (we are
  Bevy); the training loop and the exported model are the parts of interest.
- **Data question:** a model needs motion of that creature. The only creature motion we hold is Morrowind's own
  clips; a model trained on them derives from Bethesda data and could at most be trained on the user's machine
  from their install, never shipped (Open questions 2 and 6).

Neither changes the order: the biped spike (MQ12) comes first. Each gets a one-day evaluation slice (MQ17, MQ18).

## Combat (first family)

Move anatomy, sword 1H light: `ready` (hub, new: `ready.sword_1h`) -> `windup` (hold) -> `contact` (through) ->
`follow` -> `ready`. Heavy and charged add a longer hold and a deeper windup pose; chains replace the last segment
by a link to the next move's windup. Reactions (`Hit1-5` by side and tier) are two-key pieces from `ready` to a
recoil pose and back; large hits keep the physics tint (anim roadmap decision 10).

- **Order:** MQ12 spike on `light1`; then sword 1H lights 1-4, heavy, charged; then guard, parry, backstep (today
  `PoseSeq`, AN37: arm B exists, so the A/B is immediate); then 2H and the other sheets.
- **Combat judge profile** (`grade --profile combat`, MQ11): the jerk gate is off (a good strike is high jerk); new
  measures per named phase: wrist peak speed (reference ~10 m/s, MG-C0's mocap baseline; tunable), hold length at
  the windup (frames under a speed threshold), strike length after retime against `seconds`, weapon tip arc length
  and plane error (tip path against its best-fit plane), feet planted through the strike, hub error at both ends.
- **Slots:** a sheet move names its clip (combat decision 7); the generated piece goes first in `sources.ron`, the
  Morrowind clip stays as fallback. Nothing in `sf_combat` changes.

## First person

The rule stays: the eye shows the world body. What is missing is that nothing is shaped or judged from the eye.

- **Eye judge (MQ14a, numpy).** Place the eye from the head joint and camera.md's first-person eye offset and
  projection; per frame, project wrists, elbows and weapon tip. Printed per clip: share of each phase with the hand
  and weapon in frame, screen path of the tip (does the strike cross the middle band), frames where an arm or the
  weapon covers the centre (reticle zone), frames where a hand leaves by the near plane (clipping risk, FP-5).
  Per-family expectations are data (combat: weapon visible in windup, crossing in strike, clear centre at rest).
- **Eye review (MQ14b).** `clip-preview` and `level-sparring` get an eye view of the same take (key toggle and an
  inset in group review), through the real view-model pass. Verdicts gain a `view` reason tag (`fp-bad`, `tp-bad`).
- **Arm key poses in camera space (MQ15).** A pose may carry `fp = { hand_r = { screen = [x, y], depth_m = d,
  roll_deg = r }, ... }`: the same two-bone IK, with targets given in the eye frame. Two uses:
  1. as extra asserts on the shared pose (one pose that reads from both cameras: preferred);
  2. where one pose cannot serve both views, an **arms-only override piece** (`Arms` role mask, shoulder to
     fingertips) generated from the `fp` poses and baked as `<slot>.fp` through FP-6. The body below the shoulders
     keeps the world clip, so legs, shadows and co-op presentation are unchanged.
- **Scope order:** combat arms (the moves from the section above); held-item idles and use (drink, read, torch);
  interaction reaches stay runtime hand IK (interaction contact points), no clips.
- Fingers and grip: MotionBricks and Kimodo do not predict fingers (MG8b slerps them pose to pose). UniMate (MQ17)
  generates on the given rig, so every finger joint the rig has comes with the motion: it is the generated-finger
  route, evaluated in MQ17. Until then the hand poses of the object-use records (`sf.anim.hand_pose`, interaction-object-use.md, OU0-OU3; was MG7b) set finger poses per grip.

## Judges (what may hide a take)

Order = trust. Each writes `grades.json` with a `source`; only a judge at the agreement bar may hide a take; the
rest show in the overlay as advisory.

1. **AG1 gates** (built): skate, jerk, turn, hub error, foot slide. Per-family **profiles** (MQ11) pick which gates
   apply and add family measures (combat above; lying: no skate gate).
2. **Posture asserts per family (MQ1, numpy).** From the family's hub and contacts: lowest joint above the floor or
   the surface, pelvis over the seat footprint while seated, head toward the slot's +Z for `lie.bed`, both feet in
   contact when the hub says planted. Catches the AN30a class. Data beside the AN25 family table.
3. **Pose asserts and eye judge** (MQ10a, MQ14a): per pose and per clip, printed, advisory until measured.
4. **Physics tracking (MQ2, time-boxed spike).** Correction to the draft: ProtoMotions' Kimodo page documents
   converting Kimodo SOMA output and **training** a tracking policy on it; a pretrained SOMA BONES-SEED tracker is
   listed separately, IsaacLab only, and neither page says it handles furniture [V docs]. So: flat-ground clips
   only (locomotion, combat), on a rented or desktop GPU if IsaacLab will not run on the laptop; score = early
   termination + mean tracking error; stop after two days if it does not run. Seated and lying clips are out.
5. **Parked judges:** learned critics (MQ3), semantic check (MQ4). See "Parked".

**Agreement bar** (17, 20): within-prompt-group AUC >= 0.65 against owner verdicts, leave-one-group-out, with
signal left after AG1. Below it a judge stays advisory.

**Recipe triage (MQ9).** Generation runs in two rounds: 4 seeds, grade, then the rest. A recipe whose first round is
>= 3 of 4 gated, or whose first owner pass keeps none, is marked `failing` in `recipes.status.toml` with the reason
tags and makes no more seeds until its text, constraints or poses change (the status records the recipe hash).
Every batch prints keep rate per recipe, worst first: that table is the work list, not the take list.

## Review

- **Stills first (MQ13).** `clip-preview --poses <poses.toml>`: a contact sheet of key poses on the real NPC with the
  prop attached, third-person and eye view side by side, assert flags in the overlay; keys as in group review
  (reject, keep, reason tag, undo). Verdicts in `verdicts.toml` under the pose id. A piece is generated only from
  kept poses. Target: under 5 s per pose.
- **Clips second.** Existing browser and group review (AN10, AG2, AN46), now fed by recipes that passed triage.
  Combat and first-person pieces are always reviewed in `level-sparring`, both views, against the current clip.
- **Exception review in a live scene (MQ6), ambient families only.** Unreviewed pieces play on NPCs in a debug
  tavern at normal speed and distance; the owner clicks what looks wrong (`reject` + reason on the playing clip); a
  clip shown N times without a click is `maybe-pass` (N tunable). Not for combat or first person: "nobody noticed"
  selects bland motion, which is right for ambience and wrong for a sword swing.
- **Trust by recipe.** When a recipe's ungated takes reach a tunable keep rate over one owner-reviewed batch, new
  seeds are accepted on gates alone with a random 10 % spot check; a failed check returns it to full review.

Scale example: one weapon sheet = ~10 moves x ~4 poses = 40 stills (~3 min) + 10 pieces x 4 variants in A/B
(~25 min). The ambient example of the draft (6 classes x 40 pieces + 30 jobs x 5, x 8 seeds ≈ 3,200 takes, ~30 owner
hours) is not reduced by faster judging alone; it falls with triage (fewer seeds of bad recipes), trust sampling and
exception review. Target: under 3 h per pass; printed, not promised.

## Variant axes

Unchanged from the draft and the roadmap: **body style** (gait classes, own hubs, modifiers; generated per class
only for the most seen pieces) and **profession** (job loops, props, generated once in neutral and layered with
masks) stay separate so counts add. Pose-first adds a third cheap axis: **pose jitter and style hubs** inside one
recipe.

## Parked (with re-open conditions)

- **MQ3 learned critics** (un-parked for MotionCritic by the owner 2026-12-02 night; PP-Motion stays parked) (PP-Motion, MotionCritic): trained on 2022-23 SMPL generator output, no licence file in
  either repo, and our problem is recipes, not ranking. Re-open if within-recipe ranking becomes the cost after
  triage and trust sampling are in.
- **MQ4 semantic check** (text-motion model or VLM on a skeleton render): blocked on Open question 4.
- **MQ5 community review** (owner likes the idea; kept, not dropped): blocked on the output licence and on having a
  community. Pose-first makes it cheaper later: voting on stills and on 4-up pieces. Re-open after the licence
  answer.
- **MQ7 DPO on Kimodo, MQ8 reward fine-tuning (EasyTune / MotionRFT):** Kimodo ships inference code only; MotionRFT
  ships integrations for MLD and HY-Motion, a 4-GPU example and research-dataset rewards; EasyTune's reported gain
  is text alignment and training cost [V pages]. Preference tuning shifts a model toward outputs it can already
  make; nothing read today shows it adding motion a model lacks (fast, anticipated strikes) [I]. We also have 175
  verdicts where MotionCritic used 52,563 pairs. motionbricks-anything
  shows a third-party training loop for the MotionBricks architecture; if MQ18 confirms it works, training a
  MotionBricks model on our own kept clips becomes a cheaper route than tuning Kimodo and should be weighed first.
  Re-open when all hold: >= ~5,000 pairs, the derivative-weights
  licence answer, and pose-first plus triage have stalled on a measured keep rate.

## Verification

Printed tables, no pass/fail (tests rule): keep rate per recipe; owner minutes per accepted clip; per judge,
within-group AUC against owner verdicts (LOGO); per pose, assert values; per combat piece, the phase table (wrist
peak, hold, strike length, plane error) for each arm beside the current clip; hub error at ends; eye-judge table.
Exact tests on synthetic BVH: MQ1 (elbow under the floor, pelvis off the seat), pose IK and joint offsets (targets
hit, untouched joints unchanged), chain assembly (key frames equal the poses, no duplicated frame), retime (key
times land on `seconds`), eye projection (a point on the view axis lands at the centre).

## Open questions (owner)

1. **Spike verdict (after MQ20, and MQ12 when combat comes).** Does the key-pose bed chain beat the Kimodo bed takes?
   For combat: which arm, if any, beats today's `light1` in both views? If none: stop pose-first
   for combat and re-plan (more keys with `PoseSeq` and accents is the floor we already have).
2. **Poses derived from Morrowind clips** as key-pose sources (`PoseSeq` already reads them at bake from the user's
   install). Feeding them to an offline generator and shipping the result would make shipped clips derive from
   Bethesda data: proposed answer no, generated sources only.
3. **First-person override pieces** (`<slot>.fp`, arms only): acceptable where one pose cannot serve both views, or
   must every move be a single shared clip?
4. **VLMs and the 2026-11-01 rule** ("agents never judge rendering from screenshots"): does it cover an advisory
   check on a skeleton render of animation data (MQ4)? 20 read it as yes; never confirmed.
5. **Runtime generation.** motion-generation.md lists it as "rejected"; that came from an agent note, not an owner
   decision. MotionBricks is built for it and costs 4.8-9.1 ms per segment on the 4060 offline [V]. Costs: the
   demo runtime is TensorRT (NVIDIA only), ~380 MB of weights the user must fetch (we ship none), a Rust inference
   path that does not exist, and only presentation may depend on it (root motion, hit windows and contact events
   stay baked: net.md is host-authoritative). Proposed: open; MQ16 measures, nothing more.
6. **Licences:** Kimodo outputs for shipping and for community distribution; MotionBricks' agreement claims no
   ownership of outputs [V research note] but whether Bones Rigplay terms reach outputs is unanswered; the
   ProtoMotions SOMA checkpoint's terms; **UniMate's CC BY-NC 4.0 checkpoints** (may their outputs ship in a GPL
   project, and do the Mixamo / Truebones data terms reach outputs); motionbricks-anything's unlicensed `creatures/`
   additions and models trained on Morrowind creature clips (local-only at best).
   **Answered for every generator (owner 2026-12-03):** the clips the models produce may be published (repo, releases,
   community); the weights are never published, bundled or hosted. Shipping the kept clips (and clearing `private_only`
   on the `generated` source) is its own slice; motion matching (decision 11, Open question 7) can reopen.
   **Answered for UniMate (owner 2026-12-02 night):** the weights (CC BY-NC 4.0) run only on our machines to make
   clips; the clips may ship; the weights are never shipped, bundled or hosted as a service. motionbricks-anything:
   models are trained locally to make clips and never shipped (training on Morrowind's clips: owner question open).
7. **Motion matching** stays parked for "no shippable dataset" (anim roadmap decision 11). If generated clips may
   ship, a kept pose-first library is such a dataset: revisit then.

## Slices

| Slice | Deliverable | Needs | Status |
|---|---|---|---|
| MQ12 | **Combat spike (later, owner 2026-12-02):** `sword1h.light1` from 4 key poses, arms A (MotionBricks chain), B (`PoseSeq`), C (Kimodo keyframes), retimed to the sheet; phase table; owner A/B in `level-sparring`, both views | MQ10b, AN33b (retime), combat timing from clip data (decision 7), AN36, AN44a | later |
| MQ9 | recipe triage: two-round generation, `recipes.status.toml`, keep-rate table per recipe | AG1 | built 2026-12-02 (motiongen 0cb3b00; `suspect` = mostly posture-flagged, listed, never skipped) |
| MQ1 | posture asserts per family in `motiongen grade` | AN25 table | built 2026-12-02 (advisory flags; `recipes/postures.toml`); agreement vs verdicts not measured |
| MQ10a | `poses.toml`: source frame + root offset + IK targets + joint offsets + asserts, `pose:<id>` refs in link recipes; `motiongen poses` (asserts table, stills); `motiongen mine` | - | **core built 2026-12-02** (left: `fp` camera targets MQ15, `com_over_support`, weapon tip) |
| MQ10b | `[[pose_piece]]` in the link worker: chained segments, through-keys, holds, key names in `.prov.json`; cook retime onto `seconds` (combat only; needs AN33b, not built) | MQ10a | **core built 2026-12-02** (left: through-keys, cook retime, game-side key names) |
| MQ20 | **Spike first:** bed chain `sit.bed_edge` -> `lie.bed` -> `sit.bed_edge` (+ `stand.idle` ends) from key poses, MotionBricks chain vs the AN30a Kimodo takes; posture table (lowest joint vs the bed top, elbows); owner verdict in the capability scene | MQ10a, MQ10b | **generated 2026-12-02** (numbers in As built); owner look waits for MQ19 |
| MQ19 | Capability scene: a lab level with furniture and props where NPCs run step lists (go to slot, enter, loop, exit, traverse); pieces joined on hubs; a missing piece shows a marker, never a silent fallback; hub error printed per junction | test-levels, AN26c | **built 2026-12-02** (`level-life`, step lists, join log, missing marker; bed slots in the humanoid graph); owner ANIM-15 |
| MQ21 | **Content as data (owner go 2026-12-02: "we'll need that fix if we want to add new content easily"):** the clip slot manifest (`sources.ron`, today `include_str!` only) loads through `sf_vfs` / `sf_mods` like the graphs (embedded = bottom layer); new slots declared from that data alone, no graph-RON edit; dev hot re-bake: a changed manifest or generated clip re-bakes only its slots and swaps them into the running game | CONTRIBUTING "Design constraints" (content is data) | **built 2026-12-02** (wt/content-data): manifest through the VFS, manifest slots merged into the graphs at compile (`GraphRules::data_clips`), dev hot re-bake + swap (`anim_hot`); ANIM-16 awaiting owner |
| MQ11 | `grade --profile <family>`: gate sets per family; combat phase measures | MQ10b | todo |
| MQ13 | `clip-preview --poses`: stills contact sheet, both views, verdicts per pose | MQ10a | todo |
| MQ14 | a: eye judge (numpy); b: eye view in `clip-preview` and `level-sparring` | first-person.md FP-2 | todo |
| MQ15 | `fp` targets on poses (camera-space IK); arms-only `<slot>.fp` pieces | MQ10b, MQ14, FP-6, owner Q3 | todo |
| MQ6 | exception review in a debug scene (ambient), trust-by-recipe sampling | interaction slots, `clip-preview` | todo |
| MQ2 | ProtoMotions tracking spike, flat ground, 2 days max | IsaacLab env | later |
| MQ16 | measurement: MotionBricks links at runtime (ms, VRAM, fallback path), report only | owner Q5 | later |
| MQ17 | UniMate evaluation (1 day): install, `rig_preprocess` on the Morrowind humanoid rig and one creature rig; text takes and keyframe in-betweens on the bed and chair key poses (arm D; was the MQ12 poses, which wait on combat); note: quality against Kimodo, VRAM, failures | MQ10a, owner Q6 for any use beyond evaluation | todo (beside MQ22) |
| MQ18 | motionbricks-anything evaluation (1 day): read `creatures/`, run the spider model outside Godot, list what training needs (data, hours, GPU), say whether its loop can train on our own clips | MG8 env | todo (beside MQ22) |
| MQ22 | Automatic key poses: Kimodo frame + contact corrections computed from the furniture's data (surface, backrest, footprint, contact targets); no hand-written numbers per pose (the MQ20 and BG-180 poses had them); chairs and beds rebuilt, owner side by side in `level-life` | MQ10a | **done 2026-12-03** (owner PASS ANIM-17) |
| MQ23 | Scaling test: wall lean, counter lean, door push end to end on MQ22; cost per action (agent min, GPU s, owner min, keep rate) | MQ22 | **built 2026-12-03** as a first ambient batch (As built); ANIM-19 awaiting owner; door push left |
| MQ24 | Mass production loop over the AN25 families, then style batches AN18-AN24 | MQ23, MQ13, MQ6, MG9, BG-183 | todo |
| MQ25 | Creature families on creature and beast rigs with the tool MQ17/MQ18 picks | MQ17 or MQ18, owner Q6 | first family built 2026-12-03 (UniMate; guar, nix-hound, mudcrab; "As built"), ANIM-18 awaiting owner |
| MQ3 | MotionCritic trial: advisory score per take, agreement with owner verdicts (owner 2026-12-02 night: un-parked) | AG1 | todo (agent) |
| MQ4, MQ5, MQ7, MQ8 | see "Parked" | re-open conditions | parked |

Order (revised 2026-12-02 night; roadmap: `docs/roadmaps/anim.md` Stage 7): MQ22, MQ23; MQ13, MQ11, MQ6 before any
large batch; then MQ24. MQ17, MQ18 beside them. Combat (MQ12, then MQ14, MQ15) when the owner moves it up.

## As built

**2026-12-02, MQ10a/MQ10b core and the MQ20 spike** (scrib-motiongen; no research pass: the spec covers it).

- `motiongen/poses.py`, `recipes/poses.toml`: `[[pose]] id, from (hub: | clip:<bvh>#<frame> | pose:), place { x, z, yaw, y },
  joints [[joint, [x, y, z]]] (M = Rx Ry Rz, right-multiplied), ik { hand_l|hand_r|foot_l|foot_r = { height, forward, side } },
  assert { <point>_<height|forward|side>, lowest, trunk_pitch_deg, heading_deg = [lo, hi] }`. Character frame: pelvis XZ on
  the floor, heading = (left hip - right hip) x up (defined lying down; supine it points to the feet), `side` outward per
  limb as Kimodo's hand keys. Two-bone IK bends the mid joint to the target distance then swings the upper joint; the end
  keeps its world rotation; out of reach is clamped and reported (`reach`, `miss_cm`). A pose only placed from a hub stays
  that hub (`from_hub` in provenance). `motiongen poses [ids] --out <dir>` prints the measures and asserts and writes 1 s
  still BVHs; `motiongen mine <dirs> --pose <id> | --assert name=lo,hi` scores every frame of every take against the
  asserts and prints the best frame per take (it found a clean long-sit in a rejected chair take that sat on the floor).
- `[[pose_piece]] id, keys = [{ pose, name, tokens|seconds, hold_s, placement }], solids = [{ min, max }], variants =
  [{ tokens = [per segment] }]` in link recipes: one MotionBricks segment per key from the last 4 output frames, endpoint
  correction on, hand slerp per segment, holds repeat the key frame; placement `pose` (default) keeps each key where its
  pose is placed, so poses placed in one slot frame chain without drift. Provenance: key names and frames, per segment
  tokens and raw miss, penetration of the 26 body joints into the floor and each solid (deepest cm, joint, frame, frames
  over 2 cm). `pose:` refs also work in `[[link]]`.
- **Stream race fixed** in `MotionBricksWorker.generate`: inputs were uploaded on the default stream, read on the engine's,
  and freed early; some generations returned the context as the motion (keys missed by 86 deg / 62 cm). Now synced and
  kept alive: repeat runs identical. Older link takes: BG-177.
- **MQ20 numbers** (`recipes/bed-chain-links.toml`, bed 0.9 x 2.0 m, top 0.52 m, entered from the left side): every key exact
  and deterministic. Raw model miss before correction: 8-15 deg at the sit and stand keys, 24-34 deg at lying (mostly the
  pushed arms). Worst bed penetration: stand -> lie in one segment 23 cm for 21 frames; with a Sit key 2.6-9 cm (enter)
  and 13-19 cm on the exit (a foot swings through the mattress); with a fourth, mined LegsUp key 0-4.8 cm (enter) and
  1.1-2.6 cm (exit), 0-6 frames over 2 cm. 18 takes in about 10 s of GPU. The look is the owner's, in MQ19.
- Pose `bed.lie.b52` shows AN30a's flaw in numbers: the `lie.bed` hub has its arms 0.66 m out and an elbow 5.6 cm under
  the surface; the pose pushes the hands to the sides with every joint centre 2.5 cm or more above the top.

**2026-12-02, MQ22 automatic key poses** (scrib-motiongen; researched the canonical technique: PROX, Hassan et al.,
ICCV 2019, arXiv 1908.06963, penetration + contact terms in scene-constrained pose fitting).

- `fit.py`: the body as capsules between SOMA-77 joints (`recipes/body.toml`; an end may be offset in its joint's frame:
  the sacrum point), furniture as named boxes with parameters and spots (`recipes/furniture.toml`: chair, stool, bench,
  bed). A pose with `furniture`, `at` and `contacts` starts at the spot, settles its first contact group on its surface,
  then Levenberg-Marquardt (finite-difference Jacobian) over the root offset and rotation offsets of 13 joints minimises
  penetration (every capsule sample out of every box and the floor), contact gaps, the pose's asserts outside their
  ranges (soft), and the distance from the source frame. A fit that moves nothing keeps the hub identity (joins stay exact).
- Radii are calibrated once on SOMA, not per pose: seated, Kimodo's own takes and the approved chair pose hold the hip and
  knee joints at seat level (thighs 0.01 m); lying, the approved bed pose holds the spine 0.09-0.10 m over the mattress;
  standing, the hub's toes are 0.02 m up. Seated pelvises land ~3 cm above the hand poses (lower-back capsule); the
  bake's `pelvis_fit` sets them anyway.
- Pose pieces may name `furniture` instead of repeating `solids`. `auto-chain-links.toml`: the chair and bed chains with
  the same keys, tokens and variants as the hand-fitted ones; 25 takes in 31 s; chair takes <= 1.2 cm into the
  furniture, bed takes vary (the in-between, not the keys: worst 8.9 cm, 30 frames). The game's `*.auto.*` slots take
  the variant with the fewest frames over 2 cm, then the shallowest (a rule, no agent pick). Owner check ANIM-17
  (`level-life`, green set). The root prior is per axis (`root = [x, y, z]`): across, the pelvis keeps its spot (a
  single weight let a lying body drift 3 cm); height follows the contacts. Hand flesh 4.5 cm covers ~1 cm the retarget
  onto the game body loses; a second target body gets its own body file.

**2026-12-03, MQ23 first ambient batch** (owner request 2026-12-03 night; no research pass: the spec and MQ22 cover it).

- Free-standing actions: `recipes/life-batch1.toml`, 22 Kimodo prompts (stretch, yawn, look around / at the sky, wipe brow,
  scratch head, rub neck, cross arms, hands on hips, shiver, warm hands, talk explain / listen, wave, beckon, point, bow,
  startle, flinch, kneel and inspect, nod off, drunk sway), each `act` phase from and to `hub:stand.idle` (root
  `fixed_xz` except startle, kneel, drunk), two MQ9 rounds = 8 takes each. AG1 gated none of 176; no posture rule covers
  standing families yet (gap: a standing-family profile, MQ11). Kept take per action by rule (ungated, fewest flags,
  least skate, jerk p99), runner-ups in `life1/picks.json`. Hub error at both ends: local rotation max 16-26 deg, hands
  and feet 1-5 cm (kneel 5-8 cm), the Kimodo soft-constraint range.
- Furniture: `furniture.toml` gains `wall` and `counter` (Guess sizes) and the bench's spots; poses `*.auto` for wall
  lean (source the stand hub; feet ahead + trunk 4-12 deg as soft asserts: `trunk_pitch_deg` is unsigned, the feet give
  the direction), counter lean (a mined tier1 frame, hands on the top), bench sit, bed-edge sit; pieces in
  `life-furniture-links.toml` (enter, breathing loop, exit; 36 takes in 39 s, none over 2 cm in a box).
- Game: `life.*` and `*.auto.*` slots in `sources.ron`, level `life-actions` (test-levels.md "Life actions"), reach test
  `level/life_actions_reach_tests.rs`. Cost and numbers: ledger animation 2026-12-03.

**2026-12-03, MQ25 creature lab** (scrib-motiongen `creature`, README; no research pass: MQ17 measured UniMate on our rigs).

- Clips: UniMate in-betweening (frames 0,1,-2,-1 kept) between each creature's own Morrowind poses (loops: whole cycles
  squeezed to the 60-frame window; attack: its own start and end, filled at the model's tempo), on a reference GLB whose
  rest is the NIF node rest (the skin bind pose is scattered on the nix-hound). Labels reviewed by hand (quadruped front
  legs, crab sides mirrored by the rule labeller). Transfer onto the game skeleton by joint name, exact against UniMate's
  own FK (0.0 cm); UniMate's re-encoded references sit ~12 cm (mean, guar walk) from Morrowind's (joint translations are
  dropped by its features). Walks land on Morrowind's travel; UniMate's own share is a gate (>= 50 %).
- Scrib: source `unimate_creatures` (`rig: Native`, one skeleton per file) cooks GLBs on the creature's skeleton by
  joint name (`anim.cook`, no retarget); `creature.<action>.unimate` slots list one candidate per creature, each
  resolving only on its own body. The creature graph runs `FootPlacement` (legs from the rig profile, `hips` = the
  first girdle with support legs, `body: Fit`); it compiles to nothing on bodies without support legs or with sibling
  girdles (BG-186). Test levels: `feet: true` keeps ground samples on held bodies (`HeldGrounded`).
- Numbers (pick vs Morrowind's own; jitter BH/s^2, skate = share of low foot frames sliding): guar idle 0.48 / 0.15, skate
  0.03 / 0; walk own travel 60 %, jitter 4.4 / 10.4, skate 1.0 / 0.2 (no take passes); attack 27 / 22, skate 1.0 / 0.36.
  Nix-hound idle 0.81 / 1.44; walk own travel 153 %, jitter 5.7 / 9.9, skate 0.20 / 0.10 (passes); attack 37 / 23, skate
  0.67 / 0.04. Mudcrab idle 0.49 / 0.05, skate 0.32 / 0; walk own travel 11 % (barely steps), jitter 3.2 / 6.8; attack
  4.7 / 23, skate 0 / 0.33 (passes). Run takes made, not in the lab (own travel guar 40 %, nix-hound 70 %, mudcrab 18 %).
  The cliff racer is out (BG-185). Generation: 63 takes in ~70 min on the shared laptop GPU.

**2026-12-03, BG-193 slice 2: cook foot lock and rejection** (Goal 1; no new research pass: the sourced note
`superfargoth/docs/research/animation/furniture-footlock-2026-12-03.md` is it).

- `sf_anim/src/foot_lock.rs`, `ClipRules::foot_lock` (keyed only when set), run in `Retargeter::clip_post` after the
  pelvis fit, before the mirror, on the target rig. Steps: Gaussian rotation smoothing (sigma 0.05 s, tapered to zero
  at a one-shot's ends so hub poses stay exact, wrapped on loops); contacts per leg from the foot joint's clip-space
  height over its floor (2nd percentile), Schmitt plant < 3 cm / release > 5 cm, runs >= 0.1 s, a loop's run through
  the seam is one run (lap transform for travelling loops); lock in the ground plane only (heel and toe roll kept):
  first frame's spot for a run holding it, last frame's for one holding the end, else the mean (GenMM); a one-shot
  run holding both ends slides first -> last spot (both hub joins exact) and over 2 cm apart is a conflict; smoothstep
  fade over 0.17 s outside each run (GenMM ~5 frames, Kovar blend); two-bone leg IK keeping the animated foot
  rotation. Tunables `anim.cook.foot_lock.*` (all Guess; game catalog).
- **Verdict and rejection.** End gap > 2 cm, correction > 12 cm or IK miss > 1 cm rejects: the `anim.retarget`
  product fails with `sf_anim::steps::REJECTED`. The graph compile now counts an optional reference whose product
  fails as missing (`sf_anim_graph` `available` -> `sf_bake` `RunCx::product_builds`: a failed product is a traced
  input with fingerprint `Digest::FAILED`, so the graph recompiles when it starts or stops building), so the slot plays
  its next candidate or its fallback; the bake lists them as `rejected:` lines, never as failures (a bake never fails
  on a verdict). Before this, a target-rig rule that failed (pelvis fit, mirror) failed the whole graph compile.
- **Where on.** `Source::foot_lock` (the `generated` source: `foot_lock: Some(())`); off for `contacts: false` slots
  (bodies lying on furniture) and `foot_lock: false` slots. Height alone locked a generated walk's swing foot, which
  stays inside the plant band, so the three loco cycles were exempt until BG-200 (next bullet).
- **Speed-aware contacts (BG-200, 2026-12-07).** At the edges of a low run the swing is free: frames where the foot
  overtakes the body at >= 1 m/s (`swing_speed`), then while it brakes by >= 30 % a frame (`swing_decay`) until slow
  (`plant_speed`, `plant_speed_ratio`). A slide keeps its speed, so it stays in the run and is judged as before; clips of
  a still body cook unchanged. A travelling loop with a foot that never plants is rejected. Opt-in `max_drop_m` lowers
  the body where a locked foot is out of the leg's reach. The gait cycles are locked like every other generated clip,
  with their own values (slot `foot_lock_rule`: no smoothing, runs >= 0.06 s, 6 cm of drop) and `symmetric: true` (BG-38).
- **Survey** (`mw_bake/tests/it/foot_lock_survey.rs`, Morrowind male humanoid, 101 generated candidates): 47 pass,
  54 rejected. Pass: every `life.*` and `idle.fidget.*` (skate while low 1-5 cm -> 0.0-0.1 cm, corrections <= 1 cm),
  `loco.stand.cycle` (5.1/5.9 -> 0.2/0.2 cm), the seated and leaning loops (13-35 cm -> 0.0-0.1 cm, corrections
  2-7 cm). Rejected: nearly every enter and exit (seat, bench, stool, floor, bed edge, lean wall, lean counter): a foot
  that never lifts ends 3.6-55 cm from where it started (the counter enter 53 cm, the wall enter 26 cm), i.e. the
  generated piece slides between its hubs; and four fidget loops (corrections 12.7-21 cm). Rejected slots fall back
  (seat families: the binder takes `front`, else refuses the sit). Slice 3 regenerates pieces whose feet keep the
  hub stance or take real steps.
- **Industry comparison.** Bake-time contact clean-up = GenMM `constrain_from_contact` (contact runs fixed, ~5-frame
  smoothstep) + Kovar et al. 2002 (IK to the locked foot, changes blended into neighbouring frames); thresholds are
  ours, printed by the survey (no source publishes any). Differences: we lock in the ground plane only, keep hub ends
  exact, and reject instead of projecting the root toward an unreachable foot (Kovar), since a clip a lock can't
  clean should be regenerated, not hidden (Goal 1).

**2026-12-03, BG-193 slice 3: furniture pieces on planted feet** (Goal 2; no research pass: the same note answers it,
Bethesda / UE entry points matched to their enter clips).

- Rule (scrib-motiongen `poses.py`): `stance = "hub:stand.idle"` IKs the furniture pose's ankles into the hub's stance
  about its own ankle mean (heights kept); when the hub standing on those feet would stand in the furniture, the
  shared feet move along the heading to the nearest clear spot (1 cm steps, <= 30 cm: the counter's 6 cm).
  `at = "feet:<pose>"` places the standing hub on that pose's feet, facing its way (still the hub). Poses `*.feet`
  (wall, counter, bench, bed edge) and `*.stance` (the hand-fitted chair and bed edge); recipe
  `life-furniture-feet.toml` (MotionBricks, 48 takes in 20 s). Picks: of the variants the cook passes, fewest frames
  > 2 cm in the furniture, then the shallowest, then the smallest lock correction (`FOOT_LOCK_SURVEY_DIR=feetchain`).
- Survey: 38 of 48 takes pass; the 4 bed-lie exits fail (24-36 cm: the feet land off the mattress mid-piece, then
  slide to the stance; the three-segment in-between doesn't hold them), and short-token exits fail on end gaps.
- Slots: the four MQ23 stations (12 slots) and `seat.chair.b48.{enter,exit}.front` now play `feetchain/` takes; the
  stand spots move (wall face 0.353 m behind the stand, counter face 0.151 m ahead, bench centre 0.459 m, bed centre
  0.708 m behind; `levels/life-actions.ron` boxes moved). The runtime needs nothing new: the approach (interaction.md
  IN2c4) already walks to the enter clip's start pose, which is now the entry point.
- life_joins after the bake: skate while planted 11-50 cm -> 0.0-1.4 cm on the station pieces; enter -> loop -> exit
  joins under 1 cm. Still rejected (marker shown, docs/bugs.md): floor-sit exit, bed-lie exits, the autochain chair
  and bed pieces, the sit1 seat families (chair, stool, old chair, floor, bench left), four fidget loops.

## Sources (read 2026-12-02)

- MotionBricks: https://huggingface.co/nvidia/motionbricks , https://xbpeng.github.io/projects/MotionBricks/index.html ,
  https://arxiv.org/abs/2604.24833
- Kimodo repo (inference, constraint types, licences): https://github.com/nv-tlabs/kimodo
- ProtoMotions Kimodo preparation: https://nvlabs.github.io/ProtoMotions/getting_started/kimodo_preparation.html ;
  pretrained models: https://nvlabs.github.io/ProtoMotions/getting_started/pretrained_models.html
- EasyTune: https://arxiv.org/abs/2602.07967 ; MotionRFT: https://github.com/Xiaofeng-Tan/MotionRFT ,
  https://arxiv.org/abs/2603.27185
- UniMate: https://github.com/Friedrich-M/UniMate (paper arXiv 2609.05415, not read) ; motionbricks-anything:
  https://github.com/laughtt/motionbricks-anything (repo pages only)
- Not re-read today (from the draft and 20): HY-Motion 1.0 https://arxiv.org/abs/2512.23464 ; MotionCritic
  https://arxiv.org/abs/2407.02272 ; PP-Motion https://arxiv.org/abs/2508.08179 ; OpenT2M
  https://arxiv.org/abs/2603.18623 ; PHUMA https://arxiv.org/abs/2510.26236 ; FARM https://arxiv.org/abs/2508.19926
- Overgrowth: Rosen, "An Indie Approach to Procedural Animation", GDC 2014, https://gdcvault.com/play/1020049/
- From memory, not re-read: Harvey et al., "Robust Motion In-betweening", SIGGRAPH 2020; Cascadeur.
