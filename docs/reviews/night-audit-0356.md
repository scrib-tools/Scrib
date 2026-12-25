# Night audit 03:56, 2026-12-25

Read-only, 51f3fd8ff to 2ce781fb2 (`main` 238dcb31e), 89 commits, seven working sessions.

**Verdict.** Batches 13 to 18 reached `main` and started in the game. It took ten hours, eight of them with a free
machine nobody used. No frame was gained, and the walk on Medium is slower than on batch 9: nobody had compared.

## 1. Progress or drift

- **Real:** #41 on `main` (550 files); six plays on batch 18 from 03:06 to 03:30, no crash.
- **Standing still:** the owner played from 17:49 to 17:59 and their save was last written at 18:21. The machine stayed
  "held" until their word at 02:40. Sessions 80 to 84 (8 hours, 18 dollars) built, baked and started nothing.
  `tools/loop/window_ok.sh:11,21` already tests a busy owner and two idle minutes: a hold by word was never needed.
- **No drift into the reeds:** nobody over-tuned anything.

## 2. Claims checked

1. **"Version 18: no slower": true against 12, false against 9.** `target/perf/w41_mw1`: 12.00 ms, p99 17.15, mains,
   focus clean. Batch 9 walked the same street five times at 11.57 to 11.78 ms, p99 15.5 to 16.3 (`w24c_medium1`,
   `w24_med64`). Main thread 10.0 to 10.2 ms then, 10.5 to 10.6 on 12 and 18. One run each on 12 and 18, so
   "likely", but both agree (BG-564).
2. **"Run in the game, no crash, no error": true.** `target/night/b18-*.txt`; the crash file in
   `target/play/gone-1225-032836` is the script's own kill between two starts.
3. **"I am stuck puts you on free ground": weaker than it reads.** `b15play.py:9-11` presses it standing free:
   it moved 1.4 m. A pit, a wall, the archway of BG-421: tests only. Corrected.

## 3. Design rules

Diff of 13 to 18 grepped (12,500 lines under `superfargoth/`): no game name, no `include_str!`, no content list in
Rust. New switches are off (`combat.flinch`, `combat.lean.view_pitch`, `combat.assist.early_buffer`). No breach found.

## The earlier audit, audited

17:22 wrote "the card, not the processor", and the plan stopped every processor row. True standing. Walking on
Medium the card is 87 to 90 % busy and its timed passes take 8.4 of 12.0 ms; the main
thread is busy 10.5. `PostUpdate` takes 5.75 ms there against a budget of 3.5 (`frame-budget.md:109`), and 5.14
standing with nothing moving (3.70 on 14 December, 4.85 on batch 9). Each batch adds systems that run every frame;
the card hides them when you stand; the walk pays (BG-565).

## 4. Next

Frame time, cheapest first:
1. The owner's looks, built: Medium 0.75 ms, High 0.95.
2. One run of batch 18 with the per-system timer (`o4-visibility.md`, tool `st.py`) on the walk, against the file
   of 23 December: which systems are new or grew. At most three run conditions, only if they sum to 0.5 ms.
3. After V1: the untimed 1.64 ms, the transmissive pass.

Player, before the sitting at 15:30:
1. The interface pass has no card and no game data in the cloud; its first real start is planned for 13:30, two
   hours before the owner sits. `looks.py` opens five test scenes, not "every screen" (`looks.py:60`). Write that
   script now, on batch 18, theme `quiet`; build `origin/claude/ui` at 09:00 and 11:30 too; tell the lanes what breaks.
2. Owed since the 23rd: `m4.py` with earned gold; part A's rows 1, 2, 6, 7 and the barrel.
3. "I am stuck" from the archway of BG-421.

Stop: holds by word; a working session while nothing may be built and CI hands over nothing; the fog grid and sky
table flips (0.3 ms each, look rows for a sitting about the interface).
