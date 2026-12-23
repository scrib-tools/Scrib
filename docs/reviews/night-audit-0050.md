# Night audit 00:50, 2026-12-24

Read-only, de1bd5478 to 8b2458a37 (`night/batch8`). Logs read 00:50 to 00:55.

**Verdict.** The night at last ran something: two first jobs passed, two cave fights lost. But the bench every audit
since 18:30 asked for started at 00:50 and is void, and `main` has not moved since batch 6 while three batches pile up on
it. No frame number since 18:22, and the armed scripts bring none.

## 1. Progress or drift

- **Real:** the owner's faults have code (BG-525 to BG-529, BG-534); batch 8's red tests are repaired; the first job
  passed twice on batch 7 (22:51, 23:07, with 500 health from the console, as the report says).
- **Drift, the stack:** batch 7 is held by its fight gate, batch 8 was never opened in the game, batch 9 (ten more lanes)
  was put together on top at 00:46. Nothing a player gets reaches `main`.
- **Drift, wrong night:** BG-401 (f268c5e37, 23:20) moved all 27 screens through 34 files, 44 hours before V1, tested
  without a window only. Right by the rules, nothing for a player, a risk on every window of the game.

## 2. Claims checked

1. **"Its frame rate is measured next": the bench of 00:50 is void (BG-535).** The frozen exes have no `dlss/` folder
   beside them. `target/perf/w10_xb7_1/balmora_walk@2560x1440_arm=medium-0/log.txt`: "DLSS plugin not found (sf_dlss.dll
   in target\night\xb7\dlss)", "upscaling: off -> taa". `target/night/b34.txt`: every run "failed: the exe ran without
   DLSS". Both arms draw full 1440p with TAA: bound by the graphics card, blind to what ten lanes cost the CPU. The folder
   is in `target/profiling/dlss`; `xb7`, `xb7b` and `b7dev` lack it. The coordinator knows (00:52).
2. **"One of tonight's speed changes woke much of the interface on every frame. That is repaired": true,** and the
   proper repair: `sf_tunables_bevy/src/lib.rs` (5170ffd4f) compares the store's revision, without `resource_scope`.
   Not measured.
3. **"A mod can add its own screen": half.** The record gives layer and pause; `Template("...")` names Rust that draws
   it: the test's "kettle" is drawn by the container's code (`mw_boot_bevy/src/ui_screens.rs:73`). A file that does not
   read leaves its screens out (`:24`); never seen in the game. Report corrected.
4. **The fight gate (W11) measures the script.** `main` lost 4 of 7 with the old script; at that rate two losses in a
   row come one time in three with no fault in batch 7. Three guarded runs each say as little.

## 3. Design rules

Clean. No game name added under `superfargoth/` (diff de1bd5478..HEAD grepped). One feel change is on without a look:
the calmer first person (BG-529, e7a170afa), asked for by the owner, values in a file, in the sitting list.

## The earlier audits, audited

Five audits asked for "one bench against `bench-b7.exe`"; none read the bench script against the folder it runs in,
where `dlss/` is missing since 22:32. This is the twelfth audit in 24 hours, about 5 dollars each.

## 4. Next

Frame time:
1. The bench again with `dlss/` beside each exe; one log line read before the four runs.
2. One submit a frame (O12 A): 2.4 to 2.7 ms in every diagnosis since October, the only row left over 0.5 ms.
3. The owner's two looks on High (0.95 ms, built).

Player:
1. #34 on `main`, on the bench and no crash; then every window opened once on batch 8.
2. The hour without a crash (`m6.py`): written, never run, 44 hours left.
3. The sword that misses half its swings; a new character dead after three blows (BG-434, BG-456).

Stop: new lanes into batch 9 before #34 is on `main`; rule-debt refactors until V1; fights beyond the six armed; audits
before a bench with DLSS has a number.

Estimate unchanged: High can meet its four numbers; Medium will not reach 11.1 ms by the 25th.
