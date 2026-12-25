# Night audit 18:25, 2026-12-25

Read-only, 4e3540b2a to 928a2f3c5: six working sessions (13:37 to 18:09, 28 dollars), 331 commits with the lanes'.

**Verdict.** The order "cram features" was followed: 51,000 lines in 826 files in four and a half hours. None of it is
on for a player, none was played, and the frame rate has no number since batch 12 (High) and batch 18 (Medium).

## 1. Progress or drift

- **Real:** batch 19 is on `main`. Two builds for the owner exist and open. The data preparation no longer fails on
  two creatures (BG-588), the open sea opens (BG-585).
- **Not yet progress:** mounts, ships, net, knockdown, gossip, call-outs, step sounds, spell words, the adjustable
  human: all off, seen by nobody. 54 commits say "WIP" or "not compiled".
- **Drift, speed:** `app.idle.rest` saves 11 system starts of 1,640 at 0.05 us each, is on by default and was never
  measured (ledger, 25 December; BG-591). This is the reeds the owner fears.
- **Drift, order:** the owner stopped playing at 14:43, Blender is paused since 17:19, and the six minutes of walks
  for a frame number were not run.

## 2. Claims checked

1. **"Version 19 is on `main`, every test green": true** (run 51758731605, bdf946754). Batch 20 was still running
   at 18:15.
2. **"The second build is ready, a script opened its menu and seven places": true, and less than it sounds.** The exe
   is ce55cca3a with the repaired graph file copied in (`target/night/ow16/base` equals HEAD). `places.sh` starts each
   place with its switches on and stops it after 25 s, without input. The report said "switches both ways" and
   "a break-in from start to end": corrected.
3. **"High 16.7: met": true of batch 12 only,** against the report's own rule (two runs of today). Corrected. The row
   "liking bar, switched off" was false: `ui.dialogue.standing` is on in the second build (the owner's pick). Removed.

## 3. Design rules

- No Morrowind name in the 33,000 lines added under `superfargoth/crates`; no content `include_str!`; new switches
  are off, but for the two above.
- Still open: BG-582 (Morrowind's walk distances as framework defaults), BG-583.
- The sitting list has 128 rows against the rule of eight waiting checks. The owner's own list (`for-owner.md`) holds
  twenty design sheets and not the two looks that are the only measured gains (0.75 and 0.95 ms, waiting since
  23 December).

## 4. Next

Tonight, in this order:
1. The walks, High and Medium, on the second build, with `ab app.idle.rest` in the same launch. Before any build.
2. Batch 20 into `main` when green. Two test runs of 70 minutes are left: start by 18:50 for 20:00, by 20:20 for 21:30.
3. The third build is built from the commit that goes to `main` at 20:00, not from a moving branch.
4. The two looks as one item at the top of the owner's list.
5. BG-590 for 21:30: after the subscription the owner starts builds alone, and old data fails without a word.
6. Last, a page for the owner without agents: how to build `main`, start it, prepare the data.

Cheapest frame wins: the four looks; a cap on textures per frame (up to 1.3 ms of p99); whole sets resting by state.

Most valuable for a player: a first fight by today's rules (BG-584), gold for lessons, the memory run the owner
allowed at 18:00.

Stop: more systems behind `app.idle.rest`; new features in the lanes after 18:30 (17 side branches still hold code);
new rows on the sitting list; a build of anything that is not a commit for `main`.
