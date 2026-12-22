# Night audit 10:06, 2026-12-22

Fifth step-back, read-only, on 3eac6753 to 5bc22d2d. Evidence: code, CI, night shots cg5 and m1, ledger.

**Verdict.** The player side had its best three sessions. The frame side had none: no bench since 08:30. Nobody is
over-optimising; the relay now avoids frame work. In 15 work sessions the night holds one real frame fix (03:32, the
repair of a one-day-old regression) and 0.33 ms after it.

## 1. Progress or drift

- **Real, for a player:** theft to bounty to arrest in one go, no console (3eac6753); the item leaves the shelf and the
  victim stands back (a4f941e6); a start character with a class (a081cde9); a creation screen from New Game (5bc22d2d).
- **Frame rate: nothing.** High at 1440p 17.37 ms (floor 16.7). The walk, bound by the processor, is untouched all
  night: main thread 11.38 ms, fixed step 2.02 (0.21 on 11-17), 64 slow frames a minute.
- **Half a feature, on by default:** the creator changes numbers, not the body. Shot m1: "Imperial" chosen, a Dark Elf
  stands there (BG-385). It is the first thing the owner meets on New Game.
- **Process:** five audits cost a quarter of the night.

## 2. Claims checked

1. **"New Game asks who you are": true.** `main_menu.rs:433` opens it, `start_confirmed` applies
   the pick after the baseline. Shot cg5: tabs, class list, live numbers, right by the rules (Imperial Spellsword:
   health 45, fatigue 185). Pad and Suggest: headless only. CI on 5bc22d2d: still running.
2. **"You start as somebody; old saves keep their character": true in code, not reviewed.** `stats.rs:261` builds the
   quick start in every run; `mw_saves_bevy/src/lib.rs` `decode_player_ext` reads v2, with a test. The save format
   changed (PlayerExt v3) with no review, against the rules' one exception. "8 spells on Z": tests only.
3. **"The theft chain without the console; BG-383, BG-384 fixed": true.** `pursuit.rs:317-320` (`Identify`); the reach
   test on the real guard and smith returns early without the install (CI proves nothing there). The report still
   gave both faults as open, and "one spell until character creation exists": corrected.

## 3. Design rules

- No game name entered `superfargoth/` (diff grepped). Both new crime tunables are declared, bound and listed.
- **The engine keeps the broken path as its default** (BG-387): `PlacementSpawners::fold_uncooked` is opt-in and
  order-dependent (`sf_world_bevy/src/spawn.rs:208`); a game that does not call it has BG-384 again.
- **Saves without review** (claim 2).
- BG-362 (lock tools in Rust): still open.

## The 08:34 audit, audited

"P4d first" was ignored three times, and it never deserved first place: at best 0.3 ms, standing. "The sky light
divisor alone brings High to the floor" is wrong: 17.37 - 0.60 = 16.77. Its feature order was right.

## 4. Next

One bench block of about 20 minutes, no code, before any more features:

1. The walk with lamp shadows off against on. BG-120 (lamps cast at noon on this bench although
   `shadow.lamp.day_gate` is on) and BG-356 (lamp faces in 51 of 72 slow frames) are likely one bug.
2. `ab gi.sky.resolution_divisor 2,4` and `gi.sky.steps 10,6` at 1440p: -0.83 ms together on 12-14, High near 16.5.
   Look changes: off, numbers into "To try".
3. P4d's three arms, then the water hunt is closed whatever they say.

Then code: the fix row 1 points at; else groundcover reconcile on a ring change (`sf_groundcover_bevy/src/lib.rs:430`,
every frame). Fixed step: read the systems from the existing `trace_1222`, no new trace.

Features: F4c (body, voice, dialogue follow the choice; a start weapon), then flying spells.

Stop: audits on request; crime follow-ups before F4c; water GPU cuts after the block.
