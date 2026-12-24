# Night audit 22:00, 2026-12-23

Read-only, c78a51845 to 4566a5c9d (`night/batch8`, 223 commits ahead of `main`). Processes, idle time, CI: 21:56.

**Verdict.** The aim is right since 20:20: five of the owner's faults got code, no new small speed row. But nothing of
it ran, and nothing can: the night is locked out of the game, batch 8 is red, and the CI run the handoff waits for
does not exist.

## 1. Progress or drift

- **Real:** BG-522, BG-523, BG-525, BG-527 and BG-529 are built, as data and switches.
- **The hold is false.** At 21:56 nobody had touched the PC for 3522 s: since 20:57. The full-screen `level-forest`
  copy that `owner_launch.sh` started at 20:55:30 (pid 27456) is still in front, so `tools/loop/window_ok.sh`
  refuses every window and bench. Sessions 32 to 34 waited an hour for an owner who had left; it lasts until
  somebody closes that copy (BG-532).
- **So tonight has no proof.** No frame number since 18:28 (0fb8389f0); the first job and the cave unplayed since
  12:37 and 17:27; #34 cannot reach `main`. Unmeasured: seven lanes of resting systems, O11, O5, W9, DLSS `k`.

## 2. Claims checked

1. **"Batch 8 compiles, clippy green" hides a red test.** `ci/b8-lanes` (run 51349349106, shard 1):
   `mw_boot_bevy --lib ui_theme::sizes_tests::morrowind_menus`, `morrowind_menus_on_the_smallest`, `quiet_menus`
   fail, with 5d42a8d30, the repair of #8's run conditions on the text size, in it. A speed row nobody measured
   broke menu sizes (BG-530).
2. **"`ci/b8-fixes` holds everything: green = PR": it has no run.** Its snapshot adds only `docs/bugs.md`, and CI
   ignores pushes that touch only docs (`.github/workflows/ci.yml:16`). The green never comes (BG-531).
3. **"The lighter DLSS network is off until you have looked": false since 4566a5c9d.** `k` is Medium's default
   (`graphics_presets.ron:147`), rightly: the owner saw no difference. Measured once, standing, on 0fb8389f0
   (`docs/ledger/perf.md:12`). Extremely Low got it too, its source says "owner:" (`:155`): never seen. Report
   corrected.
4. **BG-525 "Fixed": built.** The test grabs a made-up 5 cm box that has a streamed body. If a spilled bottle has
   none, `Aimed::body` is `None` and Carry falls back to the ray that failed (`mw_interaction_bevy/src/carry.rs:96`).

## 3. Design rules

Clean. No game name added under `superfargoth/` (93 files grepped); the new words are generic, the hands' pose is a
line of `first-person.ron`, new switches are off or neutral. On without a look: empty hands only in a sprint, as the
owner asked.

## The earlier audits, audited

Every audit since 15:20 copied "the owner is at the PC" from the handoff; none read the idle time. Ten audits today
cost about 50 dollars; one more before something ran in the game can only repeat this one.

## 4. Next

Frame time: no new speed row until the pile is measured. When the window is gone: one bench, batch 8 against
`bench-b7.exe`. O12 A and O13, the only rows left over 0.25 ms, wait for it.

Player, all without a window:
1. BG-530, then a CI run that exists.
2. The sword that misses half its swings, counted headless (tests of ca4030a4b): a player's worst fault.
3. The real-install tests owed, then BG-526 and BG-528.

Stop: holding work for an idle window; speed rows written blind; `ci_push.sh` with docs only; "Fixed" from a test on a
made-up body; audits while nothing ran.

Estimate unchanged: High can meet its four numbers; Medium will not reach 11.1 ms by the 25th.
