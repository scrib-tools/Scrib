# After version 1: fights count as in Morrowind
Branch `claude/after-arrows`. On by default. CI never ran on it.

## In plain words
How much a blow takes now comes from the numbers Morrowind uses: Strength, Agility, Luck, the skill with that weapon, the weapon, the armour, how tired
both are. Nothing is tuned for one fight. A blow that touches always lands: where Morrowind would miss half the time, ours takes half.

## Try it
- Options, Gameplay, first group: **Combat rules** (Morrowind, Modern), **Damage difficulty** (-100 to 100, only with Morrowind), **Enemy attacks**
  (Story, Normal, Hard: how many attack at once and how fast). A change counts from the next blow, in a fight too.
- Best in the running game with a new character: a rat, then a person with a shield. `owner_launch.sh scene level-sparring`: the two townspeople to
  the east have Morrowind's numbers. The sparring dummies were not checked for a character sheet; without one they strike with a flat number.
- Look for: a new character needs more blows than a trained one; bare hands tire and do not wound until the other lies; a shield
  sometimes stops a blow; swinging tires you and you can always swing on; big blows sometimes knock down.
- Questions: Does a weak blow (1 or 2 points) look wrong because it lands? Is the first fight fair? Do shields block too often to follow?

## What works, by tests
Both options reach the rules live. One blow of the player, a person and a creature takes what the formula gives by hand. Bare hands, block with the guard
reaction, skill, the cost of a swing and the least of 1, all through the whole combat step. The Modern set uses the same hit chance for everybody.

## Not as in Morrowind
- No misses; a light swing's strength is luck (Morrowind: how long you hold), a heavy one is full.
- Dodge, raised guard, balance and staggering are ours. One without fatigue gets up again soon.
- Worn armour's condition does not lower its rating. Other people's weapons are always whole. A creature's short blade uses Combat, not Stealth.
- Dodging costs what a jump costs, sprinting what running costs.
- Missing: four times damage on the unaware, Fortify Attack, Blind, Chameleon, Invisibility, elemental shields, werewolf claws.
- Breaking things (doors, crates) counts Strength, no longer skill, in both sets.

## Nobody has seen
Any fight by these rules: all tests ran without a picture and without Morrowind's files, on made-up people and weapons.

## Tests that ran
Whole: `mw_combat`, `sf_combat`, `sf_combat_bevy`, `mw_player_bevy`. By name: `mw_rpg_bevy` shot, prop_blow, wear, player_options; `mw_exterior_bevy` archery,
sparring, wear; `mw_mods` option pages; `mw_boot_bevy` themes. Clippy on `mw_combat`, `mw_player_bevy`, `mw_rpg_bevy`; the four census and wiki checks.

## Next
1. The owner's look; then the numbers marked **(ours)** in `bevyrrowind/docs/specs/combat-classic.md`.
2. Worn armour's condition in the rating; wear of other people's weapons.
3. The attack on the unaware (x 4).

CHANGELOG line to add: `- 2026-12-25 Fights count as in Morrowind (attributes, skill, weapon, armour, fatigue, shields), without its misses; Options: Combat rules, Damage difficulty, and "Difficulty" is now "Enemy attacks".`
