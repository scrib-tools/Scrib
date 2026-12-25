# The first fights of a new character (lane combat, `UI-PASS.md` "hits one can feel", point 3)
State 2026-12-25, 12:00: **taken back (owner): the fight follows Morrowind's rules, no number is made up so that a test wins.** Normal and
Story have the framework's numbers again ("before" below), and a person strikes with the weapon it really holds, its Strength and skill (before: a flat 10).
What follows is the record of the trial; the rest of Morrowind's rules is `combat.md` on `claude/orders`.

| `bevyrrowind/base/framework/combat/difficulty.ron` | before, and again now | in the trial |
|---|---|---|
| normal: damage the player takes | x 1.0 | x 0.6 |
| normal: foes that may strike one target in melee at once | 2 | 1 |
| story: damage the player takes | x 0.5 | x 0.4 |
| hard | x 1.5, 3 at once | the same |

The file is the game's own (before: only the framework's); a mod's layer wins. One more step needs: a row there and its name in the words.

**Run it:** `cargo test -p mw_player_bevy --lib how_often_each_skill_wins -- --ignored --nocapture`; `FIRST_FIGHTS="as shipped"` for one set of
numbers (half a minute). One fight blow by blow: `FIRST_FIGHTS_TRACE=1`, test `one_careful_fight_told`. Code: `mw_player_bevy/src/tests_first_fights.rs`.
The player is `sf_playtest`'s `fight` with `playtests/skill/`: `careful` (guards, swings after each blow), `patient` (new: swings only
once the foe's whole string is over), `careless` (swings whatever the foe does, guards one blow in ten).

**Wins of 40** (40 health against 45, level ground, poise as in the game)

| numbers | patient, 1 foe | careful, 1 | careless, 1 | patient, 2 foes | careful, 2 | careless, 2 |
|---|---|---|---|---|---|---|
| before | 15 | 1 | 21 | 0 | 0 | 0 |
| takes 0.7 | 24 | 17 | 40 | 1 | 0 | 0 |
| **takes 0.6, one at a time (now)** | 31 | 29 | 40 | 1 | 0 | 10 |
| the same, pause 1.6 s | 35 | 27 | 39 | 0 | 0 | 15 |
| takes 0.5, one at a time | 38 | 35 | 40 | 5 | 0 | 17 |

**The aim is only half met.** Against one foe a careful player now wins about three of four. Against two at once all still lose, and the
careless one does better than the careful one everywhere: no number tried changes that.
- Why (one fight traced): the careful one guards the first blow, strikes back, and the foe's next blow of the same string lands meanwhile.
  A guard lets a third of the damage through and gives no opening; whoever only swings ends the fight sooner.
- So it is a matter of rules, not of numbers. Proposals for the owner: a well-timed guard throws the foe off (the parry, combat.md C2d); a guard
  that stops more; foes of the first cave with less health.

**Where the rig differs from the cave**
- Made up: the blades' paths (from the measured reach), every clip but the attacks' (0.5 s), the same sword and a flat 10 for both.
- Everybody has the poise of a bare body of Strength and Endurance 50. No walls, no navmesh, no armour, no models; 160 fatigue each is a
  guess. The foes come straight on, without a sidestep.
- In the game itself `careful` won 3 of 5 before this change (BG-456, `playtest m3`): the cave is kinder than the rig. Run it again.

**Repaired 2026-12-25:** "Slower enemy attacks" in Options did nothing, nor did Story's own slower rate: a foe's swing now runs up at 0.7 of its
speed against a player who has it on (`combat.assist.windup_rate`, live), at 0.85 on Story. The table above has neither in it.
**Still without effect:** the row "wide parry" in Options (`sf.combat_assist_wide_parry`); no parry is built. For lane `life`: leave it out until then.
**Proposal for the owner:** a person with its record's own weapon hits for a flat 10 whatever it holds (`refresh_attack` in `defense.rs`); using
the weapon's own numbers would make a dagger a dagger. Not measured.
