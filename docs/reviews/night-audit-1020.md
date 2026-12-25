# Night audit 10:20, 2026-12-25

**Corrected 10:45:** the cave fights were 9 won of 11, not 3. The script missed six of its own wins (BG-575). Claim 2's "it did not work" is wrong.

Read-only, 44bb19d8a to e5096cfeb (`trial/ui2`), six working sessions (06:28 to 10:14, 27 dollars), `origin/claude/ui`
and `origin/claude/after` (36dc1e604, 432 code files against `main`).

**Verdict.** The relay found and repaired real faults by playing. The frame rate did not move. Three things threaten
the owner's afternoon: no fast build exists, the first fight is still lost, and the relay waits for a word again.

## 1. Progress or drift

- **Real:** a foe below a ledge stood still for five minutes, found in play, switch on (BG-572). Three faults found by
  reading `main` (BG-570, 571, 573). The interface pass has its frame number, also in a fight.
- **No feature since the order of 09:40.** The relay builds and tries; that is its part. But `HANDOFF.md` says
  "`claude/after` only when the coordinator names a commit": the third hold by word in two days.
- **Waste:** the hour of play: 59 minutes of the only machine, a dev build, two planned restarts. ROADMAP:176 asks
  two hours.

## 2. Claims checked

1. **"59 minutes, memory steady": not steady.** `target/play/m6-1225-085300.tsv`: 5,078 to 5,462 MB from minute 3 to
   25, then 4,685 to 5,591 MB from minute 29 to 50, on a loop through the same four places. Each restart reset it; no
   process lived 27 minutes. About 20 to 40 MB a minute (BG-574).
2. **"The cave is hard; a leaning swing mends that": the report leaves out the larger change, and it did not work.**
   Since 07:00 every trial build has a milder Normal (`base/framework/combat/difficulty.ron`: the player takes 0.6 of
   the damage, one foe at a time). Its proof is a rig on level ground: a careful player wins 29 of 40
   (`docs/briefs/ui/first-fights.md`, `claude/ui-hits`). In the real cave, with it, the lean and BG-572 on, the script
   won 3 of 11 (`target/night/m6-ui4a.txt`). Nobody set the two numbers side by side (BG-575).
3. **"The new interface costs nothing": true for the typical frame on Medium** (12.42 / 11.99 against 12.16 /
   12.04). The slowest 1 % is open (18.6, 16.9 against 16.6, 16.7). The fight number is a dev build in a small level.
   **High has no number after version 12**: the table's "met" describes a build seven batches old.

BG-572 is true in the code (`sf_ai_bevy/src/chase.rs:461`; on in the game's `tunables.ron:114`) and was seen once.
Its cost while a foe chases is not measured.

## 3. Design rules

`claude/after` against `main`: no game name in `superfargoth/` code, one `include_str!` (a test), the shore's new
switches act only in its levels. The pass's flipped defaults are the owner's order. `ai.nav.link.fighters` was set
on by the relay without the owner's look: a bug's repair, in the right file. The difficulty is data: right.

## 4. Next

Before 15:00, in this order:
1. A `prof` build of `trial/ui2` now: the fallback. Today's builds are dev (20 ms frames).
2. `claude/after` at the first green of `ci/after1`, or at 11:15 by `check`, without a word. Red at 12:30: the
   sitting is on the fallback.
3. Two walks of the afternoon's exe, High and Medium: six minutes, the only frame number of what the owner plays.
4. The eight lost fights: read the hour's log, no new play. For the owner: Options, Gameplay, Difficulty, Story.
5. One sitting list, features first, with the two frame looks (Medium 0.75 ms, High 0.95): the only measured gains.

After V1: run conditions per state (BG-565), a cap on textures per frame, BG-574 with one two-hour run.

Stop: waiting for a word; a sixth round of dev builds; more `ab` of switches that read as noise.
