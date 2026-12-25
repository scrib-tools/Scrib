# Morrowind's combat rules (`ClassicCombat`)

The rule set "Morrowind" behind the seam `sf_combat::CombatRules`, beside the modern one. The engine keeps timing, contact and
feel (blades, reach, flinch, sound, poise); these rules decide what a contact is worth. For everybody the same: player, people,
creatures. Status 2026-12-25: the engine's seam (`sf_combat/src/rules.rs`: `Contact::drawn`, `bearing_deg`, `DefenderState`, `Paid`, `own_difficulty`)
and the formulas (`mw_combat/src/classic.rs`, `RuleSet` in `modern.rs`) are built, and the
game fills them: `mw_player_bevy/src/defense.rs` writes `CombatStats::person`, the shield, the weapon in hand (a creature's too), its condition and the
game settings each tick, shots leave by the rule set in force, `mw.combat.classic.hit_roll.enabled` is read. The options "Combat rules"
(`mw.combat.rules`, Morrowind by default) and "Damage difficulty" (`mw.combat.classic.difficulty`) set it live; the share of 5 is in the modern set too.
Real blows through the whole step: `mw_player_bevy/src/tests_combat_person.rs`. Nobody has looked at a fight by it yet.

## Owner
- 2026-12-25, 11:55: "a blow that visibly touch should never miss, no." and "all the hit points should be computed based on attributes
  (strenght, agility etc) computed with the weapons proficiency and the weapon characteristic, like in the game. We don't fine tune
  specific encounters obviously."
- No page with options: the owner's words fix the design. What they leave open is marked **(ours)**: decided by the agents, owner to confirm.

## Industry comparison
Opened in this run: OpenMW at `4e718b5` (gitlab.com/OpenMW/openmw): `apps/openmw/mwmechanics/{combat,difficultyscaling,creaturestats,character}.cpp`,
`apps/openmw/mwclass/{npc,creature}.cpp`, `files/data-mw/scripts/omw/combat/{common,local}.lua` (armour, stagger and difficulty live there now),
`apps/opencs/model/world/defaultgmsts.cpp` (fallback values).
Three games, opened 2026-12-25:

| Game | Does a blow that touches land? | What skill does |
|---|---|---|
| Morrowind ([OpenMW `combat.cpp`](https://github.com/OpenMW/openmw/blob/6b464b5f36209d6026e945d9b568a23cc26ffc90/apps/openmw/mwmechanics/combat.cpp) 244, 316-350) | a roll 0..99 against the hit chance | raises the chance, not the damage |
| Daggerfall ([Daggerfall Unity `FormulaHelper.cs`](https://github.com/Interkarma/daggerfall-unity/blob/509126a07fef1810df23238afc29442627b01064/Assets/Scripts/Game/Formulas/FormulaHelper.cs) 814-845) | a roll against skill, the armour of the part struck, stats; kept in 3..97 | raises the chance |
| Oblivion ([UESP, the damage formula](https://en.uesp.net/wiki/Oblivion:The_Complete_Damage_Formula)) | its formula has no chance to hit | multiplies the damage: `0.2 + skill x 0.015`, the skill moved by Luck, both kept in 0..100 |

By Oblivion the series had gone from a roll to a factor on the damage. We do the same with Morrowind's own numbers: its
chance becomes the share (5 below), and the roll stays behind a switch for those who want it.


## Reuse check
`mw_stats` has the fatigue term, maximum, regeneration, encumbrance and `MwGmst`; `defense.rs` has Strength term, armour rating and
`hit_term`. The seam, `ShotPower`, `Contact::luck`, `DefenderState` exist. Ported anew: block, stagger, hand to hand, fatigue costs, difficulty.

## The formulas
GMSTs from the records, in brackets Morrowind.esm's values. "Fatigue" is the sheet's; combat's stamina is half of it.

1. **How far the swing was drawn**, `s` 0..1. A bow: its draw. A melee move says so in its sheet (generic word, `drawn`): the heavies 1. A move
   that says nothing: `min(1, 0.1 + luck)`, what `prepareHit` (`character.cpp` 1246-1254) does for a swing without a wind-up. The row's `mv` does not count for damage.
2. **Weapon**: `(min + (max - min) s) x condition x (fDamageStrengthBase [0.5] + Strength x fDamageStrengthMult [0.1] x 0.1)`; then resist to
   normal weapons, silver on werewolves. `combat.cpp` 180-222, 452-476. Creature's own attack: `min + (max - min) s`, no Strength (`creature.cpp` 258-350).
   Shot: launcher's and ammunition's chop summed (`combat.cpp` 253-262); a launcher that
   is no normal weapon takes a plain arrow past the resistance too (276). Resistance has an end at 100 points, weakness none (192-207).
3. **Knocked down**: x `fCombatKODamageMult` [1.5], by a person's blow (`npc.cpp` 659) and by any shot (`combat.cpp` 299); a creature's blow has no such term (`creature.cpp` 258-350).
4. **Armour**: `x max(d / (d + AR), fCombatArmorMinMult [0.25])`, at least 1 (`common.lua` `adjustDamageForArmor`, `local.lua` `applyArmor`).
   Creatures: the Shield effect only.
5. **The hit chance as a share**: `clamp(round(A - D) / 100, 0, 1)`, `A = (whole points of skill + Agility / 5 + Luck / 10) x fatigue term`,
   `D = (Agility / 5 + Luck / 10) x fatigue term + min(Sanctuary, 100)`, 0 for one knocked down (`combat.cpp` 316-350, `getEvasion`).
   Fatigue term: `fFatigueBase [1.25] - fFatigueMult [0.5] x (1 - current / max)`, **as it is now**, both sides. Multiplied in after the armour:
   the mean over a fight is then the original's, hits and misses together. **(ours)** What lands takes at least 1. A creature's skill
   here is its Combat value. The share counts in the wear (`Outcome::raw`, `absorbed`) too: the original's misses wear no more than a point. A shot
   takes `A` as it left (`ShotPower::accuracy`). No roll;
   `mw.combat.classic.hit_roll.enabled` (off) brings the original's roll back.
6. **Block**, of blows, never of shots (`projectileHit` does not ask): a shield in the left hand; not down, not staggered, no two-handed weapon or launcher in hand (`character.cpp` 2953; a swing of one's own does not hinder it there); attacker between `fCombatBlockLeftAngle` [-90] and
   `fCombatBlockRightAngle` [30] degrees. Chance `clamp(int(B - A), iBlockMinChance [10], iBlockMaxChance [50])`,
   `B = (Block + 0.2 Agility + 0.1 Luck) x (s x fSwingBlockMult [1] + fSwingBlockBase [1]) x (not going forward: fBlockStillBonus [1.25]; sideways and back count as still) x fatigue term`.
   Blocked: no damage, `Outcome::guarded` (guard reaction and sound show it, so it is no miss), the blocker loses `fFatigueBlockBase [4] +
   encumbrance x fFatigueBlockMult [0] + weight x s x fWeaponFatigueBlockMult [1]`, the shield wears by the damage (`combat.cpp` 71-178), ours before the resistances. Against bare hands `A` counts Hand to Hand, of a creature its Stealth value
   (`creature.cpp` 719; a creature's short blade counts Combat here, Stealth there). A raised guard stays the engine's.
7. **Hand to hand** (people; creatures that walk on two legs): `skill x (fMinHandToHandMult [0.1] + (fMaxHandToHandMult [0.5] - min) s)` from **fatigue**;
   from health x `fHandtoHandHealthPer` [0.1] when the struck one is down (`combat.cpp` 478-530; Strength does not count: OpenMW's default). Under 0 fatigue it goes down (`character.cpp` 387), ours at 0, by such a blow only (one's own swings
   stop at 0). A creature's skill is its Stealth value. No armour, no least of 1.
8. **Fatigue**: a swing takes `fFatigueAttackBase [2] + encumbrance x fFatigueAttackMult [0] + weight x s x fWeaponFatigueMult [0.25]`, landed or not,
   and never stops one from swinging; a shot or a throw takes none (`hit` alone calls `applyFatigueLoss`, 532). Regained: `fFatigueReturnBase [2.5] + fFatigueReturnMult [0.02] x Endurance` a second (`actors.cpp` 939-962).
   **(ours)** jump and dodge take the jump's `fFatigueJump*`, sprint the run's `fFatigueRun*` a second.
9. **Knockdown** from any health damage, shots and creatures too: raw damage (before armour) `>= Agility x fKnockDownMult [0.5]` and roll 0..99 `>= Agility x iKnockDownOddsMult [50] / 100 +
   iKnockDownOddsBase [50]` (`local.lua` `applyStagger`). The odds times the share of 5. The roll is a hash of the swing's luck, both ids and
   the contact point (a shot has no luck): every peer the same. Not of one that lies or stands behind a raised guard.
10. **Difficulty** -100..100 (`difficultyscaling.cpp`), `t = slider / 100`, `m = fDifficultyMult` [5]: to the player `1 + (t > 0 ? t m : t / m)`, by the player
    `1 + (t > 0 ? -t / m : -t m)`; nobody else. The steps' two damage numbers do not count on top.

**Health** comes from the records: the stored value, or `floor((Strength + Endurance) / 2) + k (level - 1)` when a person is auto-calculated (`npc.cpp` 114-172).

## The modern set
Keeps weapon maximum x `mv`, armour curve, stamina and poise. The share of 5, its least of 1 included, stands for its former invented skill term
and the share that only creatures' blows had: one function (`ModernRules::chance`), everybody, both ways. Blows at things count Strength, no skill.
The push takes the attack term over a rested average attacker's, 81.25, in both sets.

## What the engine gains (no game's name)
`Contact` says how far the swing was drawn; `DefenderState` says down, swinging, moving; `CombatRules::cost` learns what is paid for (a move, a swing, a jump, a sprint);
the rules may say that difficulty is theirs. `StandardRules` stays bit for bit.

## The setting
Options, "Combat rules": Morrowind (default), Modern; changes at once, in a fight too. "Damage difficulty" -100..100
counts with Morrowind's and shows only then. The steps Story, Normal, Hard are the row "Enemy attacks".

## Not Morrowind
No roll to hit; light swings draw by luck; dodge, raised guard, poise and stagger are the engine's; one at 0 fatigue gets up again instead of lying until it is back.
A worn piece's condition does not lower the armour rating.
Not built: critical strike on the unaware (x 4), Fortify Attack, Blind, Chameleon, Invisibility, elemental shields, werewolf claws.

## Tests
One per formula against values worked out by hand here, in the test's comment. None says who wins a fight.
