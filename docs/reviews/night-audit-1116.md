# Night audit 11:16, 2026-12-24

Read-only, 8b2458a37 to 3b6fb7ab3 (`night/batch10`), 159 commits.

**Verdict.** The best ten hours of the relay: `main` moved three batches, a crash that closed the game is repaired,
and Balmora has frame numbers with DLSS. The speed came from that one repair, not from the 25 or so commits that put
systems to rest. And a new character still cannot win the first cave.

## 1. Progress or drift

- **Real:** the full graphics card (BG-537, b87594603): 4 of 12 launches closed themselves, now 0 of 10, and the
  walk is 2 to 3 ms faster whenever the card used to fill. The loading screen on Continue (BG-536).
- **Drift, the reeds:** systems that rest. Batch 7's ten lanes against the build before them: "no gain that counts
  (all under 0.5 ms)" (ledger perf, 24th, W10). The lanes since have no number ("no milliseconds measured", kept
  without a switch). The frame follows the render thread (correlation 0.81, ledger 23rd, W4); these lanes work on
  the main thread. The plan's own rule: nothing under 0.5 ms.

## 2. Claims checked

1. **The frame table: true.** `target/perf/b10_stand/*/log.txt`: "DLSS plugin loaded", 16.60 / 17.92 and
   12.68 / 14.25; the walk in `w24c_*`. But "just met" is 0.1 ms on one run of 15 s, and "part of the gain" is all
   of it: on one exe Medium takes 11.76 ms with room on the card and 13.82 with none, and batch 7 ran at 7.7 of
   8.2 GB. Report corrected.
2. **"No longer runs out of graphics memory": true and reached in the game** (`mw_exterior_bevy/src/exterior.rs:447`,
   default 64). Its switch and code sit in the Morrowind crates (BG-540).
3. **"Eight minutes without a fault": true by the script's rule, thinner than it reads.** Twelve minutes, keys and
   mouse only (`tools/play/m6.py:1`); both cave fights lost (`target/night/m6b.txt`); frames went from 32 to about
   90 ms at 10:17 (`target/play/m6-1224-101017.tsv`). The cause the handoff calls unproven: a test build of 600 s
   started at 10:16:58 (`.sessions/build-log.tsv`). No fault of the game, and no word on the hour.

## 3. Design rules

No game name added under `superfargoth/` (diff grepped), no `include_str!`, no name list in Rust. New looks are off.
`mw.script.rest` is on: a script sleeps unless it read something outside a short list, checked against scripts that
always run. The wgpu and Bevy changes are vendored patches, as the rule asks. One breach: BG-540.

## The earlier audits, audited

00:50 sold O12 A as "2.4 to 2.7 ms, the only row over 0.5 ms". That is the main submit of 51 command buffers (ledger
23rd: 2.73 ms); part A removes the second, nearly empty one, as 20:20 had said. One flip run, then closed.

## 4. Next

Frame time (the gap is Medium: 1.6 ms standing, p99 1 to 2.5):
1. The frame budget's own Medium rows were never written into Medium's preset (`frame-budget.md:87-93`,
   `graphics_presets.ron`: none): ground tiling off (-0.88 ms at High), sky light at a quarter (-0.60), cloud steps,
   sun samples. Each is a flip of seconds in the frozen exe and one line of the sitting list (BG-541).
2. The owner's two looks on High (0.95 ms, built). Nothing else is cheap.

Player:
1. The cave fight: lost 11 times running since the 23rd, 23:25. The lean (`combat.lean.enabled`) goes first in the
   sitting.
2. The hour of play, with an empty build queue.
3. Batch 10 on `main`, then stop taking lanes that show nothing.

Stop: resting and sleeping rows; `m6.py` beside a build; more O12; audits before the hour of play has run.
