# MotionCritic trial on our Kimodo takes (MQ3, 2026-12-02)

Question: does MotionCritic reject the takes the owner rejected? If it agreed well enough it would become an advisory
pre-filter. **Answer: no.** Within-prompt-group AUC is 0.52 on 360 rated loco takes (bar: 0.65). Real mocap does not
score above Kimodo, and making the feet skate raises the score. It is not adopted as a pre-filter.

## Setup

- Model: MotionCritic (Wang et al., ICLR 2025), [arXiv 2407.02272](https://arxiv.org/abs/2407.02272) (HTML read this
  run), code [github.com/ou524u/MotionCritic](https://github.com/ou524u/MotionCritic) at commit `71e9f52e`, weights
  `motioncritic_pre.pth` from [huggingface.co/littlekoyo/MotionCritic](https://huggingface.co/littlekoyo/MotionCritic)
  at revision `e3a2be31` (the model card says MIT; the code repo has no licence file). Installed outside every repo at
  `C:\mbtest\motioncritic` (own uv venv, CPU torch). Never vendored, committed or shipped.
- Loading check: on 600 random validation pairs of MotionPercept (`mlist_mdmfull_val_corrected.pth`, from
  [huggingface.co/datasets/littlekoyo/MotionPercept](https://huggingface.co/datasets/littlekoyo/MotionPercept)), our
  load picks the human-preferred motion in 84.2 % of pairs. The paper reports 85.1 %, so the model is loaded correctly.
- Input format, read from the repo (`docs/dataset.md`, `MotionCritic/parsedata.py` `into_critic`,
  `MDMCritic/sample/critic_generate.py` `outof_mdm`, `MDMCritic/data_loaders/a2m/dataset.py`) and the paper (section
  3.1: "60 frames, 24 fps"): `[60, 25, 3]`, made of 24 SMPL axis-angle rotations (local; the pelvis global) and the
  pelvis translation relative to frame 0, Y up. Checked on the repo's own demo motions: pelvis up = +Y, start facing
  about +Z.
- Adapter: scrib-motiongen `motiongen/critic.py`, command `motiongen critic <dir> [--verdicts]` (commit `006d5fc`).
  - `rot` mode (the default) maps SOMA-77 to SMPL-24. Both rest poses are T-poses, Y up, facing +Z, so the T-pose
    global rotations transfer joint for joint.
  - `pos` mode rebuilds swing rotations from joint positions, so any BVH (LaFAN1 here) maps the same way.
  - Resampled from 30 to 24 fps; 60-frame windows with a 12-frame hop; each window turned to face +Z.
  - Scores are written to `grades.json` as `critic` = {mean, min, windows}: advisory, never a gate.
- Evaluation follows [17-autograde](../../../superfargoth/docs/research/animation/17-autograde-2026-11-12.md): reject
  vs keep+maybe; AUC = P(a reject scores lower than an ok take).

## Sanity check: real mocap vs Kimodo (free check first)

Window scores; higher = better per the critic.

| Motion | mapping | windows | mean | median |
|---|---|---|---|---|
| LaFAN1 walk/run/sprint, 6 clips x 60 s | pos | 696 | -3.39 | -3.18 |
| Kimodo loco, 60 random takes | pos | 308 | -2.87 | -2.90 |
| Kimodo loco, same takes | rot | 308 | -6.10 | -5.92 |
| LaFAN1, root pinned (treadmill: the feet skate) | pos | 696 | **-1.75** | -1.55 |
| Kimodo, root pinned | rot | 308 | **-2.26** | -1.74 |
| LaFAN1 / Kimodo + 0.03 rad joint jitter per frame | pos / rot | | -3.57 / -6.15 | |
| HumanAct12 ground truth (the critic's own data): walk / run / warm-up / lift dumbbell | native | 47 / 50 / 215 / 218 | -2.56 / -3.34 / -0.47 / -0.20 | |
| MotionPercept MDM validation motions | native | 1200 | -0.90 | |

What this shows:
- **Real mocap does not score above Kimodo** under the same mapping (-3.39 vs -2.87).
- **Skating is rewarded.** Pinning the root, so the feet slide under a body that no longer travels, raises the score
  by 1.6 (LaFAN1) and 3.8 (Kimodo). This is domain shift: the critic's training motions barely travel. The median
  root displacement per 2.5 s window is 0.07 m (p90 0.43 m), while our walks and runs cover metres. The critic's own
  ground-truth walks and runs already score 2-3 points below its in-place actions.
- Joint jitter (0.03 rad per frame) leaves the score unchanged.
- The mapping alone moves the score by 3 points (rot -6.10 vs pos -2.87 on the same takes). That is about the whole
  spread between prompt groups (sd of group means 1.8, sd within a group 1.5).

## Agreement with the owner's verdicts

loco1: 228 rated (135 reject, 60 maybe, 33 keep); loco2: 132 rated (92 reject, 39 keep, 1 maybe). `rot` mapping, full
root travel, take score = mean of its windows (`min` gives the same picture).

| Set | global AUC (unfitted, so it equals leave-one-group-out) | within-group AUC (pairs, groups) | within-group, takes AG1 did not gate |
|---|---|---|---|
| loco1 | 0.51 | 0.46 (223, 31) | 0.44 |
| loco2 | 0.63 | 0.60 (142, 19) | 0.59 |
| **both** | **0.55** | **0.52** (365, 50) | **0.51** (283, 43) |
| both, root travel removed (`--root inplace`) | 0.53 | 0.51 | 0.50 |
| both, `pos` mapping | 0.53 | 0.53 | 0.54 |

- By move type (both sets, within-group): cycle 0.52, start 0.43, stop 0.53, pivot 0.53, turn 0.63, other 0.57.
- loco2 cycles reach 0.70 and loco2 stops 0.76, but only on 43 and 17 pairs, and loco1 cycles are 0.41.
- Leave-one-group-out logistic models (both sets):

  | Features | AUC |
  |---|---|
  | AG1 metrics (skate, jerk, flight) | 0.30 |
  | critic alone | 0.50 |
  | AG1 metrics + critic | 0.46 |

  In this pooled leave-one-group-out setup a label that follows the group drags the AUC below chance (17 saw the same
  effect: 0.54). The critic adds nothing.

Owner rejects caught by a global threshold on the critic score (both sets; 227 rejects, 133 keep+maybe):

| Threshold | keep+maybe hidden | keeps hidden | rejects caught | caught that AG1 did not gate | caught that neither AG1 nor posture flagged |
|---|---|---|---|---|---|
| < -8.73 (hides 10 % of ok) | 14 / 133 | 8 / 72 | 31 / 227 (14 %) | 28 / 186 | 27 / 185 |
| < -7.64 (hides 20 % of ok) | 27 / 133 | 14 / 72 | 53 / 227 (23 %) | 46 / 186 | 45 / 185 |

A random filter that hides the same share of takes would catch 10 % and 20 % of the rejects. The critic does barely
better, and it hides 8-14 keeps on the way. The rejects it catches mostly sit outside the AG1 gates (28 of 31) and the
posture flags (12 flagged takes in all), but the critic has almost no signal anywhere.

## Verdict

**Not adopted as a pre-filter.** It misses the bar: within-group AUC 0.52 against 0.65, with no signal left after AG1.
The sanity check explains why. On locomotion the critic scores how much the body travels and the style of the action
class, not whether the motion looks right, and it rewards foot skate. The `critic` field stays in `grades.json` as an
advisory number, and the `motiongen critic` command stays available for other families.

What would fix it (not done, no training in this slice):
1. **Domain:** fine-tune on our own within-group pairs, as 20 section 3 proposes: a small head on frozen MotionCritic
   features. Our ~365 within-group pairs are far below the 46.7k pairs it was trained on, and the frozen features
   already reward skating, so the head would have to unlearn that.
2. **Root-aware input:** score in-place and add skate from our own gates. Tried as `--root inplace`: 0.51, no better.
3. **Mapping:** SMPL betas or real SMPL rest offsets would remove a few degrees per joint. The rot/pos gap shows how
   sensitive the score is to the mapping, but neither mapping agrees with the owner, so the mapping is not the
   bottleneck.
4. **Families closer to its data:** in-place ambient actions (fidget, lift, drink: HumanAct12/UESTC classes) are
   in-distribution. The command can score a future ambient batch once it has owner verdicts.

Rerun (CUDA, other sessions permitting; check `nvidia-smi` first):
`C:/mbtest/kimodo/.venv/Scripts/python.exe -m motiongen critic "<scrib>/animation packs/generated/loco2" --critic-home C:/mbtest/motioncritic --device cuda --verdicts`
(the Kimodo venv has CUDA torch; the critic's own venv is CPU-only).
