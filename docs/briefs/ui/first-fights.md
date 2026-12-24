# The first fights of a new character (lane combat, `UI-PASS.md` "hits one can feel", point 3)
State 2026-12-24, 22:20 UTC: **measured once, no number of the game changed.** The rig lacks poise (below); close that first.

**Run it:** `cargo test -p mw_player_bevy --lib how_often_each_skill_wins -- --ignored --nocapture` (under 2 minutes).
Code: `mw_player_bevy/src/tests_first_fights.rs`; `Arm` is a row of numbers to try. The player is `sf_playtest`'s own `fight` with the files
`playtests/skill/careful.ron` and the new `careless.ron` (swings whatever the foe does, sees late, guards one in ten, no lock).

**Before** (normal takes 1.0, pause 0.8 s, two at once; 40 health against 45; 40 seeds a row)

| skill | foes | ground | won | 95 % | median s | health left in wins | blows taken / dealt |
|---|---|---|---|---|---|---|---|
| careful | 1 | level | 5 | 5-26 | 6.8 | 14 | 6 / 1 |
| careful | 1 | foe lower | 5 | 5-26 | 6.8 | 14 | 6 / 0 |
| careful | 2 | level | 0 | 0-9 | 2.7 | - | 4 / 1 |
| careful | 2 | foe lower | 0 | 0-9 | 2.7 | - | 4 / 1 |
| careless | 1 | level | 40 | 91-100 | 3.7 | 40 | 0 / 5 |
| careless | 1 | foe lower | 40 | 91-100 | 3.7 | 40 | 0 / 5 |
| careless | 2 | level | 3 | 3-20 | 3.4 | 7 | 4 / 4 |
| careless | 2 | foe lower | 3 | 3-20 | 3.4 | 7 | 4 / 5 |

"Foe lower": a 32 degree slope, 0.75 m at 1.2 m; the median between the two at a blow was about 0.4 m.

**What it says, in this rig.** The careful one guards the first blow, strikes back into its recovery, and the second blow of the chain
interrupts it (seen in one traced fight, seed 0). The careless one swings first, every blow staggers the foe, and it takes none in the
median fight: less damage to the player or a longer pause cannot make it lose. How far that holds in the game depends on poise.

**Where the rig differs from the cave**
- **Poise is missing, and it matters most.** Nobody has a pool (`poise::add` needs records), so every unguarded blow staggers. In the game
  light blows only flinch while the pool holds (`tunables.ron` `combat.poise.*`). The careless wins are not to be believed before that is in.
- The game's `tunables.ron` is not read; the pause and the lean are set by hand.
- Made up: the blades' paths (from the measured reach), every clip but the attacks' (0.5 s), the same sword and a flat 10 for both.
- No walls, no navmesh, no armour, no models; 160 fatigue each is a guess. The foes come straight on, without a sidestep.

**Next, in this order**
1. Poise in the rig: `poise::add` with a small `RecordDb`, the base mod's `combat.poise.*` through `Tunables`. Measure "before" again.
2. The game's own difficulty table: `PlayerFiles::from_vfs` reads `framework/combat/difficulty.ron` (planned as V5 in `base-content.md`), the host puts
   it into `CombatDifficulty` before the options rows are built (`CombatSettingsPlugin::cleanup`); the game's file goes under `bevyrrowind/base/`.
3. One at a time: `normal` 1.0 to 0.7; the pause 0.8 s to longer; one attacker at a time on normal. Story stays easier, hard at least today's normal.
4. The normal test: the numbers reach the fight from the files, the steps are ordered. Then the difficulty spec and the wiki line.

**Found, not touched:** `startup_rate` of the difficulty and the slow-windups row in Options reach nothing.
**Proposal for the owner:** a person with its record's own weapon hits for a flat 10 whatever it holds (`refresh_attack` in `defense.rs`); using
the weapon's own numbers would make a dagger a dagger. Not measured. Nothing for the owner to try yet.
