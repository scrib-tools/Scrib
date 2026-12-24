# Night audit 20:20, 2026-12-23

Read-only, cc991833e to 049f57de5 (`night/batch7`, #34). Numbers recomputed from the csv files.

**Verdict.** The speed work stopped digging small rows and found the right wall. The drift moved: ten lanes (159
commits, 23,000 lines of Rust) went into batch 7 between 18:54 and 19:35, and what the report says about speed and
about playing was proven on versions before them.

## 1. Progress or drift

- **Real:** the wall is named. `w5_walk`: frame 13.17 ms, main thread 11.86, render thread 11.22; the frame follows
  the render thread (0.81, recomputed: true). `graph_submit` is 4.1 ms of it.
- **Drift:** four rows written but not compiled, across seven crates; two (O5, W9) are worth 0.1 ms each, under the
  plan's own 0.5 ms rule. Sessions 25 and 27 built and committed nothing (5.5 dollars).

## 2. Claims checked

1. **The frame table "batch 7": stale.** Its numbers are of 0fb8389f0 and f2799410d. The head, 549bd8929, the exe
   the owner plays, has none. Batch 6's merge cost Medium 1.06 ms (BG-495). Report corrected.
2. **"From New Game you can play a first job to its payment, twice in a row": true of batch 3 (04:22).** Last play:
   batch 5, 12:37 (`target/night/b5m2.txt`): paid, then `FAIL save`, logged nowhere. Not replayed on batch 6 or 7.
   The cave: last on 17:27's exe. Since then lane-gaps put run conditions on nine fight systems, tested without a
   window only (`docs/ledger/perf.md:26`). Batch 7's gate to main asks for neither play (BG-520).
3. **"Seen: height" (the sword, PLAN A4): one miss of two swings** (`docs/ledger/combat-feel.md`, last line): a lead.
4. **"Merged lamp passes: no gain, stays on":** the suite's verdict is inconclusive, +0.19 ms merged
   (`target/perf/w5_walk/summary.md`). The plan says no gain = off.

## 3. Design rules

No game name in the lanes' framework code (diff grepped), except Morrowind people as fixture names in
`sf_crime/src/tests_stolen.rs` (BG-521). What breaks is a record file, not Rust. `magic.words.enabled` and
`ui.legend.enabled` are off. On by default and never seen: breaking things (`mw.rules.interaction.break`), whose
test over the real records has not run on this batch; bodies that block.

## The earlier audits, audited

18:32's "the tail, not the top": right shape, wrong order. Steady frames of `times.tsv`: no main-thread system over
0.6 ms; `PostUpdate` is 655 systems, 2.5 of its 6.9 ms in systems under 0.05 ms. Rows cannot bring Medium to 11.1 ms.
Four audits asked for atmosphere tables every Nth frame; nobody did it or refused it.

## 4. Next

Frame time, cheapest first:
1. **One bench of the head** against `bench-b7.exe`: it can only find a loss; that is its point.
2. The owner's three looks: 1.65 ms of GPU, built.
3. O11 from the tree (0.3 ms), O5 and W9 in the same round.
4. **Submit: 2.4 to 2.7 ms in every diagnosis since 19 October, never cut.** O12 part A (one submit) is small. Part B
   (shared encoders, a patch of vendored `bevy_render` with an ordering risk) only after the cost per command buffer
   is read from the csv files on disk.
5. Atmosphere tables every Nth frame (0.34 ms; Medium standing is GPU-bound, 12.6 of 13.65).

Player: replay the first job and the cave on the head; the hour of play (milestone 6) has never started, 36 hours
before the freeze; milestone 4 with earned gold; the sword: count hits headless, then decide.

Stop: O9's six rows (0.4 ms together), new gauges, lamp rows, uncompiled edits during a hold. While nothing may
compile, write the play scripts for milestones 4 and 6: Python needs no build.

Estimate unchanged: High can meet its four numbers; Medium will not reach 11.1 ms by the 25th.
