# Night audit 13:35, 2026-12-25

Read-only, 3610bbaa7 to 4e3540b2a (the owner's build), six working sessions (10:23 to 13:28, 25 dollars).

**Verdict.** The relay followed the order of 09:40: features came in, nothing was tuned. But at 13:35 the build the owner plays at 15:00 does not exist, its test run failed, and nobody has opened it
or measured one frame of it. The frame rate has not moved since batch 12.

## 1. Progress or drift

- **Real, for a player:** people strike with the weapon they hold, by its record and their own Strength and skill;
  before, everyone did a flat 10 (20b959827, `mw_player_bevy/src/defense.rs:198`). New characters start with empty
  hands and the milder numbers are gone, both the owner's order. Seven new scenes opened once. The engine sample
  plays without Morrowind.
- **No frame time:** 1,559 files and 109,000 lines sit past `main` without one number. High was last measured on
  batch 12.
- **Drift in the order of work:** the owner's exe waits in the build queue behind a dev build that has run since
  12:46. It serves three scene openings; the other is the afternoon.

## 2. Claims checked

1. **"The owner's build is 4e3540b2a, ready 14:15": not yet a build.** `target/night/ow15.txt` holds two lines; the
   compile has not started. `ci/after6` failed 25 tests at 12:47; the repairs are "not tested here" (`HANDOFF.md`),
   and both runs (51737177500, 51738133785) still had all three test shards open at 13:33. Ready is 14:20 to 14:40
   at best.
2. **"Milestones 1, 2, 3 passed": true only of the old rules.** Every pass had a starting weapon and, since 07:00,
   the milder Normal. Both went at 12:01. `m3.py` still wins "with the sword"; no script ran since (BG-584). The
   report said so near its end, not where it says "you can". Corrected.
3. **"A script opened each new place": true of seven.** Night camp, raised water, the open sea, the weather ridge,
   rivers and hamlets never opened (`HANDOFF.md`). The report does not list them: right.

## 3. Design rules

- **Morrowind's numbers as framework defaults:** the people host moved `directive_drive.rs` from `mw_walkers_bevy`
  into `sf_people_bevy` with OpenMW's distances: no walk to a place farther than 102.4 m, in any game (lines 297,
  317; BG-582).
- `.nif` names in framework test fixtures (`sf_physics_bevy/src/rides_tests.rs:106`; BG-583).
- Kept: difficulty and chargen are data in the game's files; new features are off in the game; no content
  `include_str!`.
- The sitting list is 23 KB against the rule of eight waiting checks: it needs an order.

## 4. Next

Before 15:00:
1. The owner's exe first. Nothing new enters the build queue ahead of it.
2. Not ready by 14:40, or it fails to open: the sitting starts on `target/night/xui4`, said in one line.
3. No agent plays the fight (owner 12:05). The sitting list's first line tells the owner: empty hands at the
   start, where a first weapon is, Story if the cave is lost.
4. Two walks, High and Medium, six minutes: the only frame number of what the owner plays.
5. `main` only on a green run; a red shard does not hold the owner's build.

Cheapest frame wins, unchanged and unseen: Medium's two looks (0.75 ms), High's two (0.95 ms).
After V1: run conditions per state (BG-565), a cap on textures per frame.

Most valuable for a player: a first fight that can be won by Morrowind's rules (BG-584), earning the gold for
lessons, a two-hour run for memory (BG-574).

Stop: dev builds ahead of the owner's exe; new scenes on the sitting list after 14:45; any `ab` of noise.
