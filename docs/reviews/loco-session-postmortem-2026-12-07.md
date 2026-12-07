# Post-mortem: walk, jog and sprint session, 2026-12-07

For the one new session that replaces this one and the interaction session. Read beside
`docs/reviews/interaction-session-postmortem-2026-12-07.md`. Everything is stopped. Claims marked *hypothesis* were
not tested.

## 1. Result: failed

Owner, after `level-gait-lab` (ANIM-20; relayed by the interaction session):

> results are abysmal. 5h session for jog / run and walk anims that are, frankly, shit. less worse than the previous one
> (well, debatable for the jog: I think the older one was less worse) but still very very bad. elbows very high and far
> away from the body, the running is very stiff and the walking is feminine for a male character. [...] it took 5 hours
> and many tests (mostly useless, as far as I can tell) to reach that poor state. Waste of tokens.

ANIM-20 is a **FAIL**. Do not merge the new clips as they are. The four questions of the check (straight, feet, sprint,
better) missed all three things he saw at once: elbows, stiffness, character.

## 2. What went wrong

1. **The numbers measured what was easy, not what looks good.** The pick among 196 takes used facing, skate, seam, speed,
   cadence, arm swing and bob. Nothing measured elbow height or distance from the body, stiffness or style. The clips
   went from 118 to 5 cm/s of skate and the owner may still prefer the old jog. Our own ledger had said this: metrics
   score at chance against his verdicts (AUC 0.54 on 16 metrics in `motion-quality.md`, 0.52 for MotionCritic).
2. **He saw nothing until the end.** My first measurement was at 12:31. All 196 takes existed at 13:01. The window opened
   at 14:57. Looking at raw takes at about 13:00 would have rejected the batch before the wiring, symmetric step, test
   level, facing test and merge were built on it.
3. **It was the third batch of the same method.** loco1 (2026-11-12) and loco2 (2026-11-26) were also text-prompted Kimodo
   cycles on a forced path, and most were rejected. loco3 changed the constraints, not the method. The question should
   have been "can this model make a good run at all?".
4. **The control experiment was dropped.** I had proposed real motion capture (LaFAN1 walks, runs and sprints are on disk,
   local use only) through our own retarget and graph, beside our clips. When the owner named the sideways run, I
   replaced it with "regenerate". So we still don't know how much of the bad look is the clip and how much is our pipeline.
5. **The prompts asked for nothing in particular.** "A person walks forward at a relaxed pace", "A person runs forward at
   a steady pace": no sex, weight, build or attitude. A walk that doesn't read as male is no surprise.
6. **One symptom became the whole goal.** The sideways run was real and was fixed in the numbers. I treated it as the
   problem, when the owner had opened with "the big issue is animations".
7. **Process cost more than the work.** Three engineer agents in turn on one branch (two handed off with their context
   full, the first past 300k, against our own rule), each re-reading the code. Builds shared with two other branches.
   About 1,800 added lines, tests and docs included, for three clips. I also accepted side requests from the
   interaction session (floor pick-ups, then stool and bed edge) while the main result was unseen.

*Hypotheses for the look, cheapest to check first:*
- **Elbows:** the retarget raises the upper arms for this source by 10.5 deg, plus 4 deg on our skeleton (`sources.ron`
  `pose_offsets`, `target_pose_offsets`). Those were tuned on 2026-11-12 against arms too close to the chest, on walks;
  the same ledger line says runs did not have the shoulder drop they correct. They may now push the elbows out.
- **Stiffness:** each loop is a single stride averaged with its own mirror image (`symmetric`), which removes natural
  variation and may flatten the upper body.
- If real motion capture shows the same elbows in the gait lab, the retarget is at fault and every source will look wrong.

## 3. What was done

| Item | State | Worth keeping? |
|---|---|---|
| Foot contact at import is low *and* slow (BG-200), `e490df1d` | tests green; no furniture clip refused that passed | Yes, any source needs it. Can be taken alone. |
| Sideways run (BG-38) | the old jog and sprint clips were skewed; the player controller adds under 0.01 deg (`3f9a852f`) | The finding, yes |
| New walk / jog / sprint (loco3), `symmetric`, `91abb1a2` | owner FAIL | No |
| `level-gait-lab`, `d6c0c632` | works: Alt+5 switches clip set, Alt+6 sets the pace | Yes, as the place to compare any source |
| Mirrored clips (BG-244), `66abed95` | measured, **not fixed**: fingers and weapon / shield bones are 60-87 cm off on the 12 right-side seat enters / exits | Real bug, still open |
| Floor and low-top pick-up / put-down clips | generated; nobody has seen them move | Unknown: look first |
| Stool, bed edge, chair b54 sit-downs | stopped at 8 ungraded takes; not asked for by the owner | Ask him |
| Starts, stops, turns; sword swings | not started | - |

## 4. Where everything is

- **`wt/loco-regen`**, slot `D:\Gamedev\scrib-wt\npc-ai`, HEAD `d6c0c632`, not pushed. **A merge of main (`d167125b`) is in
  progress and uncommitted**: 73 changed files, no unresolved conflict. The checks on the merged code were never
  confirmed. `git merge --abort` there returns to `d6c0c632`; the agent's conflict resolutions are lost, nothing else.
  No review was done. The ANIM-20 entry exists only on this branch and still says "awaiting owner": set it to FAIL.
- **scrib-motiongen** (`D:\Gamedev\scrib-motiongen`, main): 6 unpushed commits, `b4c7d10` to `1ae4a8c` (`3c33782` is the
  interaction session's). Uncommitted sit2 drafts: `poses.toml`, `sit2-links.toml`, `sit2-kimodo.toml`, `evals/sit2/`.
- **Clips** (`animation packs/generated/`, untracked):
  - `loco3`: 196 takes, the picks failed.
  - `use3`, `use3b`: superseded.
  - `use3b2`: candidates for `lowtop` and `floor2`. `use3c`: candidates for `floor` and `floor.bucket`. Picks in each
    `picks.json`. Passed our numbers only; the drop into the squat is still abrupt on the floor pick-ups. I have no
    import (foot lock) verdict for them.
  - `sit2`: 8 stool takes, ungraded.
  - `loco2/verdicts.toml`: about 40 takes the owner marked "keep" on 2026-11-26, never tried in the game. His keep means
    "relatively best", not "good".
- **Shared bake cache**: last baked, as far as I know, from this branch before the merge, so it has the old pose slot
  names. `owner_launch.sh` re-bakes at the next launch.
- Detail and commands: `.sessions/loco-regen.md`. `.sessions/heading.py` and `trace.py` are throwaway scripts.

## 5. Owner direction (2026-12-07, relayed)

> As for Kimodo and animations: I think it should only be used to generate poses that motionbricks interpolates in
> between because generally speaking, it's not as great in practice as it is on paper. I think that combat / walk / jump
> etc are very important animations that are far outside the model's abilities.

So: Kimodo makes key poses, MotionBricks makes the motion between them, and no more text-to-motion cycles. Known limits
of MotionBricks from our own measurements: pieces of 0.6-1.9 s, no fingers, and the feet slid in our furniture pieces.
A walk or run loop built that way is untested.

**Open, and the owner's to decide:** where walk, run, jump and combat come from if they are outside the model's
abilities. What is known: paid packs are out (no budget); on 2026-12-02 he also said no mocap packs; Mixamo allows use in
a game but not handing out the files, per a 2022 forum FAQ (Adobe's own page could not be read), so players would have to
download it themselves; LaFAN1 can't be shipped; I found no free sword capture we could clearly ship.

## 6. Proposed next steps

1. **Control first, under an hour, no new systems.** Put one LaFAN1 walk and one run in `level-gait-lab` in place of the
   old set, and let the owner look. Good: our pipeline is fine and only the source matters. Same elbows and stiffness:
   fix the retarget before making or choosing any clip.
2. Then the owner chooses the source for walk, run and combat (section 5).
3. One clip at a time, shown raw within 30 minutes of existing. Wiring, tests, docs and merge only after he says yes.
4. Take BG-200 and the gait lab from `wt/loco-regen`; leave the loco3 picks and `symmetric` behind.

**Rules that would have prevented this session**
- The owner looks at raw takes before anything is built on them. Numbers only reject broken takes; they never pick.
- The same method failing twice means changing the method, not its parameters.
- One visible goal per session. Requests from other sessions wait until it has been seen.
- When the look is the problem, ask him what looks wrong before choosing what to measure.
