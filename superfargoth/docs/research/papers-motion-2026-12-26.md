# Papers against our code: motion and physics (2026-12-26)

For agents. Outside claims are from documents opened on 2026-12-26 (PDF text or page text). "Ours" from code, specs and wiki
read the same day at HEAD b7cc59170 plus another session's uncommitted edits. "p." = PDF page; "abs" = abstract. A paper's ms
are on its hardware, not the RTX 4060 laptop. Nothing was run. Cloth on characters and faces: `papers-characters-2026-12-26.md`.

Links: [Clavet16] https://media.gdcvault.com/gdc2016/Presentations/Clavet_Simon_MotionMatching.pdf .
[LMM20] https://theorangeduck.com/media/uploads/other_stuff/Learned_Motion_Matching.pdf .
[Disp] https://theorangeduck.com/page/code-vs-data-driven-displacement . [Dead] https://theorangeduck.com/page/dead-blending .
[UEwarp] https://dev.epicgames.com/documentation/en-us/unreal-engine/pose-warping-in-unreal-engine .
[DeepMimic] https://arxiv.org/pdf/1804.02717 . [AMP] https://arxiv.org/pdf/2104.02180 .
[DReCon] https://theorangeduck.com/media/uploads/other_stuff/DReCon.pdf .
[ARC] https://80.lv/articles/inside-the-magic-of-machine-learning-that-powers-enemy-ai-in-arc-raiders .
[Small19] https://matthias-research.github.io/pages/publications/smallsteps.pdf . [Solver2D] https://box2d.org/posts/2024/02/solver2d/ .
[VBD] https://arxiv.org/pdf/2403.06321 . [AVBD] https://graphics.cs.utah.edu/research/projects/avbd/Augmented_VBD-SIGGRAPH25.pdf .
[Box3D] https://box2d.org/posts/2026/06/announcing-box3d/ . [ORCA] https://gamma.cs.unc.edu/ORCA/publications/ORCA.pdf .
[Power14] https://arxiv.org/pdf/1412.1082 . [Cont06] https://grail.cs.washington.edu/projects/crowd-flows/continuum-crowds.pdf .
[RDR21] https://gta.com.ua/img/news/making-horses-rdr2-gdc2021.pdf (a copy of Rockstar's slides on a third-party host).
[Lo01] https://www.ieda.ust.hk/dfaculty/so/pdf/Lo+So-2001-AE.pdf . [Osc] https://pmc.ncbi.nlm.nih.gov/articles/PMC5965835 .
[XAG117] https://learn.microsoft.com/en-us/gaming/accessibility/xbox-accessibility-guidelines/117 .
[Cine] https://docs.unity3d.com/Packages/com.unity.cinemachine@3.1/manual/CinemachineDeoccluder.html .

## 1. Locomotion and clip choice

**Motion matching.** Ours: not built; state machines, a speed blend space, inertialization (`animation.md` "Motion matching:
later"; no matcher in `crates/`, only the foot-distance measure in `sf_anim_graph/src/instance/starts.rs:4`).
- Published: [Clavet16] searches all mocap every frame by pose and future trajectory (p.40, p.51). [LMM20] replaces the stored
  database with networks; memory of plain matching grows linearly with data (p.1).
- Difference: deliberate. Both select among a large consistent capture set; we have packs and Morrowind's hand-keyed cycles.
  Learned matching shrinks memory, it does not make missing motion.
- Verdict: **reject for now** (needs a large database). Keep the seams (trajectory, inertialization, bake features).

**Inertialization.** Ours: quintic offset decay with two refinements, `sf_anim_graph/src/inertial.rs:1-30` (Bollo 2018, per the
module; the talk itself not opened here). Curves (foot contacts) are not inertialized (`locomotion-rethink-2026-11-11.md` 1a).
- [Dead] extrapolates the old clip and blends into the new one; a different trade, not a proven gain for us.
- Verdict: **keep**.

**Displacement: code or clip.** Ours: the mover's springs drive; root motion is consumed one frame late for montages
(`locomotion.md` "Industry comparison"); `anim.join.*` settles stops. [Clavet16] lets code own the simulation point and lets
animation move the body clamped 15 cm from it (p.68). [Disp] describes the same pair, synchronization then clamping.
- Verdict: **keep**; the clamp idea is worth it only where start/stop clips play.

**Starts, stops, turns.** Ours: turns in place built and on for walkers (awaiting owner ANIM-22); start/stop clip states and
settle steps built but **off** (`anim.steps.clip_parts` `sf_anim_bevy/src/param_switch.rs:28`, `anim.steps.on`
`sf_anim_graph/src/foot_steps.rs:19`, `start_phase` `:66`); distance curves cooked (`sf_anim/src/distance.rs`).
- Published: the design (distance-matched clips, else computed steps) is already researched and owner-picked (`foot-steps.md`, C).
- Player notices: the most of anything here: feet sliding or popping at every stop and start, third person and every NPC.
- Cost: built; needs the owner's look and its ms. No research left. Verdict: **needs measurement/look, then on**.

**Stride and orientation warping.** Ours: `StrideWarp` in the humanoid graph (`mw_humanoid.animgraph.ron:635`, max 1.2).
`OrientationWarp` is implemented (`sf_anim_graph/src/asset.rs:1033`, `compile.rs:1120`) but **no shipped graph uses it** (grep
of `base/animation` and `mw_graphs/src`: none). `locomotion.md`'s table lists it as ours: stale.
- [UEwarp]: orientation warping turns the leg IK bones to the movement direction, up to 180 degrees of lower body from
  analog input while the upper body keeps facing; stride warping spaces the feet to the capsule speed; slope warping is marked
  unfinished.
- Player notices: diagonal movement and strafing while locked on; feet going one way, body another.
- Cost: a graph row plus a look; CPU small (not measured). Verdict: **small change**.

## 2. Foot placement, slopes, stairs, balance

Ours: `FootPlacement` (probes, lock, heel-to-toe, unplant angle, pelvis spring, turn holds), `StrideWarp` grade, `Lean`,
`BodySway`, on (`procedural.rs`; `animation.md` wiki). Stumble and brush are off (`body.stumble.enabled`, `body.brush.enabled`).
- Code vs engines: ALS and Overgrowth comparisons already opened (`foot-steps.md`); the ledger's verdict is that the IK stack is
  the industry's and the base clips are the problem (`docs/ledger/animation.md`, 2026-11-12 audit). No new paper beats that.
- Not seen in code: predictive (look-ahead) foot traces on stairs; a grep of `procedural.rs` for look-ahead/predict found none.
  No published source opened this run describes it, so no claim that it is standard.
- Balance: [DReCon]-style learned control is topic 5; our rule-based stumble (`sf_controller/src/balance.rs`) exists.
- Verdict: **keep**; stairs **needs the owner's look**.

## 3. First-person camera

See `first-person-feel-2026-12-26.md` (engines' bob, smoothing, landing numbers) and `first-person-steady-eye.md`. Added only:
- [Lo01] p.1: oscillating a virtual scene raised nausea and SSQ scores at significantly higher rates than no oscillation.
- [Osc] (vection study): priming with simulated viewpoint oscillation sped up self-motion feeling and did not appear to raise
  sickness. So oscillation is not always harmful; neither study tests game head bob.
- [XAG117]: avoid bob, shake, weapon sway and motion blur, or let the player turn them off.
- Ours: bob off by default (`sf_camera/src/comfort.rs:49`), one stride clock (`stride.rs`), eye rig `camera.fp.rig`.
- No study of gaze stabilisation in games was opened. Verdict: **keep** (off by default); steady eye as specced.

## 4. Third-person camera

Ours: one sphere cast pivot-to-eye, push in fast, ease out slow (`sf_camera/src/collision.rs:63-75`); lock-on acquire/break/
re-acquire and a behind-the-character look (`sf_camera/src/lockon.rs:185-251`). On.
- [Cine] (Unity's deoccluder) also offers: a minimum occlusion time before moving, separate damping when occluded and when
  clear, and strategies that keep height or distance (move round) instead of only pulling forward.
- Difference: we only pull forward, at once. Player notices: camera snapping in forests, doorways, among posts; and in fights
  near walls the view closing onto the character's back.
- Cost: small CPU (a few extra casts). Verdict: **small change** (occlusion delay for thin things; keep-distance sidestep),
  after the owner says the camera bothers him. Nothing opened on framing several enemies; John Nesky's talk is blocked.

## 5. Ragdolls, hit reactions, get-up, physics-driven characters

Ours: Delirium active ragdoll for humans (on by default), partial-ragdoll tint for hits, our limp/powered Rapier ragdoll with
reaction machine for creatures, engine get-up pick by pelvis tilt (`knockdown.md`, `body.down.enabled` off).
- [DeepMimic]: one policy imitates a clip in physics; training takes several days per skill (p.13). [AMP]: an adversarial prior
  learns style from unstructured clips without choosing clips (abs). Both need offline RL training per body and skill.
- [DReCon]: a policy tracks a motion-matching target, trained on 10 minutes of capture (p.3); its authors say it fell within an
  AAA budget, single thread on a Xeon E5-1650 v3, and could not yet get up naturally (p.10).
- Shipped: [ARC] Embark uses reinforcement learning (with adversarial motion priors for quality) only for legged robots'
  locomotion under behaviour trees; 5-10 people for years, nearly cut several times (interview, 2026-03-31).
- Difference: deliberate. Player would notice better recovery and many-legged creatures on rough ground.
- Cost: a training pipeline we do not have, plus per-character inference and higher sim rates.
- Verdict: **reject for humanoids now**; revisit for a large legged monster. Keep Delirium + powered drives. Already noted gap:
  brace/protect behaviours (`physics.md` comparison), not from these papers.

## 6. Rigid bodies and cloth: the solver

Ours: rapier3d 0.36.1 (`Cargo.toml:150`), 60 Hz, default 4 solver iterations (rapier `integration_parameters.rs:416`; we set only
`dt` and max corrective velocity, `sf_physics/src/world.rs:202-203`; extra iterations per ragdoll body). Cloth: our PBD in
small fixed steps, one constraint pass, long-range attachments (`sf_cloth/src/sim.rs:1-12`), off (`cloth.enabled`).
- [Small19]: n substeps with one XPBD pass beat n iterations: less stretch at similar cost (12.4 vs 13.5 ms, 150k particles,
  p.1). Our cloth already does this.
- [Solver2D]: Catto compared solvers and shipped soft constraints with sub-stepping ("Soft Step", formerly TGS Soft) in Box2D 3.
- [VBD]: unconditionally stable elastic bodies; [AVBD] adds hard contacts and joints: 110,000 blocks, 4 iterations, 3.5 ms
  solver / 9.8 ms with collision on an RTX 4090 (p.1). Built for GPU mass simulation; not our load or hardware.
- [Box3D]: Catto's 3D engine (June 2026): sub-stepping, wide SIMD contacts, determinism, large worlds. C17, alpha.
- Difference: match (the current standard family). Verdict: **keep** rapier and our cloth. VBD/AVBD **reject**. Box3D: **watch**;
  no measurement says it is better for us. Raising substeps for long joint chains: **needs measurement** only if a joint bug shows.
- Wind on rigid bodies or loose things was not researched. Cloth look and ms: **needs measurement** (never benched).

## 7. Navigation and crowds

Ours: Recast/Detour via navmesh-rs, corridor following, route graph for far travel (not HPA*, `nav.md` comparison), ORCA in
`sf_controller/src/avoid.rs` (0.05-0.09 ms for 150 agents, `locomotion.md`), crowd-lod spec (build state not checked).
- [ORCA]: half-plane velocity constraints, each agent independently, thousands of agents (abs). Ours matches for agents.
- `nav.md` "Crowds and avoidance" says static obstacle lines (walls, navmesh edges) are **added**; `avoid.rs` shows only agent
  lines (grep for wall/segment/static found none), and `locomotion.md` says "not built". Player notices: people in narrow
  places pushed into walls by avoidance, sliding along them or jamming.
- [Power14]: human avoidance energy follows time-to-collision, not distance, and reproduces many crowd phenomena (abs). Could
  give earlier, smoother give-way than ORCA; no cost number opened; no determinism study.
- [Cont06]: a shared grid potential per group moves thousands, at 2-5 updates/s in their Python/C++ (p.7); suits few groups with
  shared goals, not individuals with their own errands.
- Verdicts: ORCA **keep**; wall half-planes **small change** (build what the spec says, or correct the spec); power law
  **reject unless the owner dislikes the passing**; continuum **reject**; route graph **keep**; far crowds **as specced**.

## 8. Mounts and four legs

Ours: `sf_mount` + `sf_mount_bevy` with a stand-in body, per-gait speed and turn rate, `mounts.enabled` off; legs, rider pose and
clips not built (`mounts.md`).
- [RDR21] (the slides the spec could not open): blend trees scaled badly, so animation features are extracted automatically and
  looked up (p.12+); **lateral "drift"** movement so a horse can change direction and pivot tightly (p.11-19); gait is "effort",
  each with overlapping speed ranges, not tied to speed (p.23); no one-shot transitions: accelerate/decelerate as their own
  looping parametric cycles (p.26); loop-based starts and stops with procedural layers (p.29); rider driven from the horse's data
  with shared sync tags (p.33+); IK alone did not do for slopes, so clips got a slope dimension (p.39); terrain read ahead with
  navmesh and physics casts, speed penalties (p.43+); about 210 locomotion archetypes (p.42).
- Difference: we have no data for that volume. What transfers without it: overlapping speed ranges, a little lateral drift,
  speed change separate from gait change, terrain read ahead (our `dares` already does part), sync tags for the rider.
- Player notices: a horse that turns like a car, gait snapping at thresholds.
- Cost: rules in `sf_mount`, CPU small. Verdict: **small change** to slices 3 and 5 of `mounts.md`; clip volume **reject**.

## Ranking (seen most, for least cost)

1. Turn on start/stop clips, settle steps and start phase (built, off): owner's look and ms.
2. Orientation warping in the humanoid graph (built, unused).
3. Wall lines in ORCA (specced as done, not in code).
4. Third-person occlusion delay and sidestep.
5. Mount steering rules from [RDR21], before legs are built.

## Blocked: open in Chrome

- Bollo, Inertialization, GDC 2018: https://media.gdcvault.com/gdc2018/presentations/Bollo_David_Inertialization_High_Performance.pdf (403)
- Nesky, 50 game camera mistakes, GDC 2014: https://media.gdcvault.com/gdc2014/presentations/Nesky_John_50_CameraMistakes.pdf (403)
- Head-pose mismatch and cybersickness: https://link.springer.com/content/pdf/10.1007/s10055-023-00909-6.pdf (503)
- ARC Raiders GDC 2026 session page: https://schedule.gdconf.com/session/learning-to-move-physics-based-enemy-locomotion-in-arc-raiders/917319 (403)
- Meta locomotion comfort page (fetched, not used; check by eye): https://developer.oculus.com/resources/locomotion-comfort-usability/
- Not tried this run: Holden's Batman Arkham Origins snow talk and the 80.lv piece behind `foot-shapes.md` (ground prints, not
  motion); Mach & Zhuravlov (TLOU2, GDC 2021).
