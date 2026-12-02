# Creature generators: UniMate (MQ17) and motionbricks-anything (MQ18), evaluated 2026-12-02

Question: can either tool give Morrowind's creatures (and beast races) generated motion, the way Kimodo and
MotionBricks give humans theirs, and at what cost? Both were installed and run on the owner's laptop (RTX 4060
laptop, 8 GB). Numbers only; the look is the owner's (where the files are: "For the owner" at the end).

Decisions in force (owner 2026-12-02 night): UniMate weights (CC BY-NC 4.0) may run locally to make clips that ship,
never shipped or hosted; motionbricks-anything models are trained locally, never shipped. Open: whether clips from a
model trained on Morrowind's own creature clips may ship. Everything below that touches Bethesda data stays local
(`private_only`).

## Verdict

- **UniMate: works on our rigs, today, with caveats; the only path to text-prompted creature motion.** It took the
  Morrowind humanoid (`base_anim.nif`, 32 joints) and the guar (`r/guar.nif`, 49 joints, skinned) straight from the
  user's install, and the SOMA rig with our bed and chair key poses, and generated every take asked for, no failure.
  Limits that matter for us: clips are fixed at 2 s (60 frames at 30 fps); in-betweening pins the key poses exactly
  but **not the root position** (takes end 0.13-0.56 m from where the key pose stands); jitter matches Kimodo on a
  walk but is 20x Kimodo's on an idle and 6-10x MotionBricks' on the in-betweens; generation is slow on the laptop (~30 s per 2 s clip, GPU-bound); rig setup needs a person or an
  agent to check joint labels (the rule labeller called SOMA's thighs "shins").
- **motionbricks-anything: a locomotion controller trainer, not a clip generator.** The shipped spider runs outside
  Godot from Python (ONNX, CPU) and reproduces its model card (planted-foot slide 0.22 m/s vs 0.21 stated). It plays
  forward/side/turn commands only: no idles, attacks or other actions, no text. Training wants 10+ minutes of motion
  per creature; a Morrowind creature holds a median 41 s of animation, of which ~4.5 s is locomotion. Its loop does
  accept our clips (smoke run below), but a usable model needs either far more data or a synthetic gait generator
  per body plan, like the one its authors wrote for the spider.
- **Recommendation:** UniMate for creature and beast-race clips (MQ25), with two pieces of our own around it: a root
  fix-up that lands in-betweens on the key pose's root, and the review gates we already run on SOMA takes (skate,
  jitter) extended to any rig. motionbricks-anything only if the owner later wants runtime creature locomotion
  (MQ16-like question), fed by gait synthesis, not by Morrowind's 4.5 s of cycles. Next slice: "UniMate creature pass"
  below.

## MQ17 UniMate

Source read: github.com/Friedrich-M/UniMate @ b78c7807 (README, `data_process/rig_preprocess/README.md`,
`requirements.txt`, `unimate/inference/sample.py`, `unimate/utils/motion_utils.py`); model card
huggingface.co/Linzhan/UniMate (CC BY-NC 4.0 checkpoints, 74.1 M-parameter denoiser, flan-t5-base text encoder,
"samples are fixed at 60 frames (2 seconds)", contact can slide or penetrate, provenance of Truebones-trained models
"unclear"); project page linzhanmou.com/unimate; arXiv 2609.05415 abstract page.

**Setup.** `C:\mbtest\unimate`, uv venv (Python 3.10, torch 2.5.1+cu124, pip `bpy` 4.0, the `Motion` git package):
installs as documented, ~25 min download. Checkpoint `unimate_uniml3d_f60_v3` (step 150k): 1.2 GB.

**Rigs.** No NIF-to-glTF path exists in our repo (grep: none). Used the Morrowind Blender Plugin
(github.com/Greatness7/io_scene_mw @ ad56d1ad, GPL-3.0) through pip `bpy`, plus a small TES3 BSA reader, to turn the
user's own NIFs into GLB (local only). Helper scripts: scrib-motiongen `evals/creatures/` (fd0b679).

| Rig | Source | Joints | `rig_preprocess` | Notes |
|---|---|---|---|---|
| Morrowind humanoid | `base_anim.nif` (weapon/shield bones dropped) | 32 | 7 s, labels from rules, 0 flags | no skinned mesh in that file: armature-only GLB (body parts are separate NIFs) |
| Guar | `r/guar.nif` | 49 | 16 s; first build failed ("facing undefined"): the export lies on its side, fixed with `--rest_rotation x90` | front legs labelled arm/hand/finger (Biped template); root bone `Bip01 Pelvis` sits at ground level in this rig, so the model's root channel runs ~5 cm off the floor, unlike its training rigs |
| SOMA (key poses) | our pose BVHs, fingers dropped (77 > the 71-joint limit) | 28 | rule labels called `LeftLeg`/`RightLeg` (thighs) "Shin" and picked the shoulders as facing pair; fixed by hand in `annotation.json` | a held pose is trimmed away as "static": key clips are a smoothstep blend A -> B, 61 frames |

**Text takes** (3 prompts x 3 reps on each rig, `--cfg_scale 3`): every take generated. Peak VRAM 1.6 GB reserved
(1.2 GB allocated). Time: 557 s for 18 clips without renders, ~70 s of it start-up, then ~185 s per batch of 6
(about 30 s per 2 s clip, GPU at 100 %, nothing else on the GPU). The model card's "real time" is not what this
laptop gets. Measured with our own simple checks (scrib-motiongen `evals/creatures/motion_metrics.py`, same code on
every rig; BH = the rig's rest height; positions from the model's joint-position channels):

| Takes (mean of the reps) | skate ratio | jitter BH/s^2 | travel BH | FK vs positions, BH |
|---|---|---|---|---|
| UniMate humanoid walk (2 s) | 0.13 | 5.4 | 1.31 | 0.013 |
| Kimodo `loco.walk.cycle.1` (6 takes, 6 s) | 0.22 | 5.9 | 5.46 | - |
| UniMate humanoid idle | 0.006 | 6.6 | 0.03 | 0.026 |
| Kimodo `stand.idle.old` (8 takes) | 0.0 | 0.32 | 0.02 | - |
| UniMate humanoid "attacks forward" | 0.012 | 14.5 | 0.18 | 0.029 |
| UniMate guar walk | 0.013 | 10.9 | 0.08 | 0.075 |
| UniMate guar idle | 0.001 | 10.8 | 0.02 | 0.053 |
| UniMate guar "attacks forward" | 0.10 | 15.4 | 0.36 | 0.088 |

Skate ratio: of foot-frames within 0.03 BH of the clip's floor, the share moving faster than 0.42 BH/s (our own
threshold pair; it rises with walking speed, and Kimodo's walk is faster, so the walk rows are not a like-for-like
quality ranking). Read: idle jitter is 20x Kimodo's; the guar's "walk" travels 0.08 BH in 2 s (the humanoid's 1.31),
so it walks nearly in place (UniML3D's animal captions often say "in place"); on the guar the rotation channels
(what drives a mesh) drift 5-9 % of body height from the joint-position channels (1-3 % on the humanoid).

Pitfall found: FK of UniMate features must use the cond's `tpos_offsets`; with `offsets` it is wrong even on
ground-truth features (1.8 canonical units off). The tool's own renders and mesh driving are unaffected.

**In-betweens** on the SOMA rig (`--inbetween --keep_frames 0,1,-2,-1`, 3 reps each; prompts "sits down on the edge
of a bed", "lies down on its back", "sits down on a chair"): 9 takes, peak VRAM 0.9 GB, 198 s including renders.

| Transition | key pose error | end root XZ error (m) | root travel needed / made (m) | skate | jitter BH/s^2 |
|---|---|---|---|---|---|
| bed stand.left -> sit.edge.b52 | 0 | 0.39, 0.39, 0.48 | 0.45 / 0.03-0.07 | 0.11 | 14.5 |
| bed sit.edge.b52 -> lie.b52 | 0 | 0.13, 0.26, 0.28 | 0.30 / 0.02-0.42 | 0.10 | 24.0 |
| chair stand.front -> sit.b48 | 0 | 0.48, 0.36, 0.56 | 0.48 / 0.01-0.12 | 0.37 | 19.7 |
| MotionBricks `seat.chair.enter.front.b48` (same poses, 4 takes) | exact by construction | 0 | 0.48 | 0.0 | 1.6 |
| MotionBricks `bed.lie.enter.left(.k4)` (8 takes) | exact by construction | 0 | 0.75 | 0.03-0.07 | 2.4-2.5 |

UniMate pins the pose (joint rotations, root height, velocities) at the kept frames, but the root's ground position
is integrated from velocities and is not pinned: the body arrives in the right pose in the wrong place. Usable only
with a root warp after generation (spread the end error over the clip), which MotionBricks does not need. The 2 s
window is also short for a sit-down from 0.5 m away (MotionBricks took 44 frames for the chair, 108 for the bed).

**Licence.** Code MIT; checkpoints CC BY-NC 4.0; training data under Mixamo, Objaverse-XL and Truebones terms, and
the model card itself calls the provenance of Truebones-trained models unclear. Within the owner's 2026-12-02
decision (local use, clips ship, weights never ship).

## MQ18 motionbricks-anything

Source read: github.com/laughtt/motionbricks-anything @ 947d8bcd (`creatures/README.md`, `NOTICE`,
`creature/README.md`, `creature/core.py`, `creature/rollout.py`, `models/spider_v3/MODEL_CARD.md` and
`MODEL_CONTRACT.md`, `bodyplans/quadruped/README.md`, `bodyplans/spider/README.md`, `tools/smoke_test.py`).
Code Apache-2.0 (`NOTICE`); spider weights CC BY data with attribution; dog weights non-commercial (MANN data).

**What it is.** Per creature, three small nets (FSQ tokenizer, 4-layer pose transformer, root MLP; 3.0 M + 0.7 M
parameters for the spider) that turn a keyboard command (forward, side, yaw rate) into 32-frame plans of joint
**positions** (no rotations: the engine fits bones to positions), replanned every 12 frames. No text, no actions:
the spider card says its attack and damage clips are in the data "but no command starts them".

**Run outside Godot.** `C:\mbtest\motionbricks-anything`, venv Python 3.12 + CPU torch 2.15 + onnxruntime 1.32. The
CPU smoke test passes (`SMOKE_PASS`, 384 s). Our Python ONNX runner of the shipped contract
(`evals/creatures/creature_onnx_run.py`) matches the JSON test vectors (tokens equal, pose diff 1.4e-6) and plays
command scripts: walk 20 s, planted-foot slide 0.22 m/s (card: 0.21), 61 % of foot-frames planted; a 20 s tour with
4 m/s and turns, 0.36 m/s. 15-17 ms per plan in Python ORT (card: ~2.4 ms in their C++ runtime). No GPU needed.

**What training a creature needs** (from the README and code):

- Data: world joint positions at 30 fps per clip, a skeleton spec JSON (joints, parents, contact joints, root,
  front, optional mirror map and `orient` joints), a train split and a held-out split with windows of 128+ frames.
- Amount: the README's rule is that a small model trained from scratch needs 10 minutes or more; below 5 minutes it
  claims freezing NVIDIA's big model plus LoRA does 4-5 % better, but no LoRA code is in the repo. Dog: 41 min of
  mocap. Spider: 23 s of real clips + 26 min from a hand-written, spider-specific gait generator.
- Time and GPU: "about 10 minutes on one GPU" for the dog; default steps 6000 (tok) + 6000 + 4000 (pose) + 4000
  (root).

**Our clips** (`evals/creatures/mw_creature_motion.py`, text keys of every `meshes/r/x*.kf` in the three BSAs): 90
files, median 41 s of animation each (max 84 s, Bloodmoon horkers), all 90 together 63.6 min; locomotion groups
(walk/run/swim/fly forward/back/left/right) median 4.5 s per creature, max 16.9 s. The guar: 31.6 s, of which
walkforward 2.1 s and runforward 2.4 s; no group reaches 128 frames (longest idle4, 3.9 s).

**Smoke run on the guar's own clips** (local, `private_only`). `nif_anim_positions.py` bakes `xguar.nif` + `xguar.kf`
to joint positions (pip `bpy` + io_scene_mw), `mw_creature_dataset.py` cuts them by the text keys into a
`dataset.npz` + `creature.json` (49 joints, the 6 hind toe tips as contacts; train = all 18 groups, 30.3 s;
held-out = walk and run cycles looped to 140-186 frames). Then the README's six steps at smoke length on the CPU:
tokenizer 300 steps (351 s), pose 300 + 200 (133 s), root 200 (119 s), export (7 s): **the loop accepts our clips and
exports a model our ONNX runner plays** (test vectors match). As expected at this size the model is degenerate: the
tokenizer collapsed to one code per head (`codes_used` [1,1,1,1,1], held-out error 24.7 cm), and a 12 s walk keeps
every foot planted. Two format snags: the held-out closed-loop eval needs windows of 188 frames (6.3 s; no Morrowind
group is that long even looped twice, so it ran with `--no_heldout`), and the bake must keep Y up as exported (an up
axis estimated from feet to spine tilts on a biped like the guar and puts walk speed into root height). Conclusion:
the loop can train on our clips mechanically, but 30 s per creature is ~1/20 of the README's 10-minute floor; a real
model needs per-body-plan gait synthesis (the spider's generator is spider-specific) or another data source.

## For the owner (files, local only)

- UniMate text takes, animated onto the guar mesh and the humanoid armature (open in Blender, File > Import > glTF):
  `C:\mbtest\out\unimate\samples\text\animated\*.glb` (18; the humanoid has no mesh, bones only). Stick-figure videos
  of the same takes: `C:\mbtest\out\unimate\samples\text\animations\*_fk.mp4`.
- UniMate in-betweens on the SOMA rig (stick-figure videos; `*-gt_*` is the input blend, not a take):
  `C:\mbtest\out\unimate\samples\inbetween\inbetween\animations\`.
- Spider (motionbricks-anything, shipped model): `C:\mbtest\out\mba_spider\walk.mp4`, `tour.mp4`.
- Guar smoke model (degenerate by design, only proves the loop): `C:\mbtest\out\mba_guar\run\walk.mp4`.
- Numbers: `C:\mbtest\out\unimate\metrics_*.jsonl`.

## Next slice (proposed, MQ25 when the owner says go)

UniMate creature pass: export every creature and beast rig from the install with the same scripts (agent-reviewed
labels, rest rotation), add a root warp for in-betweens, a 2 s chaining rule (`--motion_expand` for longer actions),
and port `motion_metrics.py` into `motiongen grade` so non-SOMA takes are gated like SOMA ones; then a first family
(guar idle, walk, attack) for an owner look in a creature test level.
