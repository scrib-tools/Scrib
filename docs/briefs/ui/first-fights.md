# The first fights of a new character (lane combat, `UI-PASS.md` "hits one can feel", point 3)
State 2026-12-25, 03:50 (Bangkok): read from the code, nothing measured or changed yet. Built after the hit feedback (`hits.md`).

**Why it is hard (from the code).** Every human foe hits for a flat 10 (`mw_combat/src/lib.rs` `DEFAULT_ATTACK`); `refresh_attack` (`mw_player_bevy/src/defense.rs`) skips a person with the loadout of its record, so a dagger's own numbers are not used.
A chain is 10 + 10 + 12. With 40 health and no guard: dead on the 4th blow, 3.1 s against one foe, 1.0 s against two (two may strike at once). Guarding everything: dead on the 11th, about 9 s. The foe (45 health) needs 4 to 5 blows, and at the cave's
way in most of them passed over her (4 of 24 landed; BG-456), which `combat.lean.enabled` answers.
Nobody has a log of the owner's six deaths; the order of the causes is a judgement.

**Levers.** `superfargoth/base/framework/combat/difficulty.ron`: normal takes 1.0 of a foe's damage, story 0.5, hard 1.5; attackers at once -1 / 0 / +1. `combat.npc.tokens.melee` 2, `combat.npc.tokens.cooldown_s` 0.8 s. All of them hold for every fight, not for this cave.
Found on the way: `startup_rate` of the difficulty and the slow-windups row in Options reach nothing.

**Measure first.** The rig of `duel()` in `mw_player_bevy/src/tests_sparring.rs` runs here without an install, with the shipped sheet and tactics, but counts no wins. `sf_playtest` has the profile `careful` in the game, `careless` only in the sample.
Wanted: both profiles, 40 seeds each, 40 against 45 health, one and two foes, level and 0.75 m above; the wins before and after each change, one change at a time.

**To try, in this order:** the damage a foe's own weapon does; then `normal` 1.0 to 0.7; then the pause 0.8 to 1.5 s; then one attacker at a time on normal. A game's numbers belong in its base mod, not in the framework's file.
