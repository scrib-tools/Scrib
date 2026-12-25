# After version 1: creatures are hit on their own limbs
Branch `claude/after-creature-limbs`. Switch `mw.combat.creature_limbs.enabled`, **off**. CI never ran on it.

## In plain words
Off, a creature is struck on one upright capsule around it, larger than a low animal. On, it is struck on its own head, trunk, legs and tail, at its own
size. The parked work was in `claude/after` already; new here are an answer and two repairs in the engine.

**Does leaning into the blow cure the sword that passes over a rat?** In tests yes, as far as the bent blade reaches. On a made-up low
animal no upright blow landed; leaning, 113 of the 116 that any angle can land did.

## Changed with the switch off too
- A limb held low and far out (a foot, a hand near the ground) could be passed through without a hit, people's too. Now it counts.
- A leaning blow without a step forward is aimed at where the foe stands, no longer nearer.

## Try it
`owner_launch.sh scene level-climb --set mw.combat.creature_limbs.enabled=true`: a nix-hound comes for you. Or a rat in the running game. The switch is
read when a kind of creature first appears: restart to compare. Longsword, light x3 and heavy, from near and from two steps away.
- Does the blow go down to the animal and land where the blade touches it?
- Does a blow that visibly misses beside it stay a miss?
- Do more blows miss than with the switch off?

## Known
The step forward stops where an upright blade would land; a bent one reaches less far. A low animal standing sideways more than 1.3 m away is missed.

## Nobody has seen
Any of it: no picture, no Morrowind files. The real rat with the real sword moves was not measured again (`swings_at_a_rat`, needs the bake).

Line for `docs/bugs.md`, BG-434: 2026-12-25: headless on a made-up low body the lean lands 113 of the 116 blows that any angle lands, upright none; not on the real clips; ledger combat-feel. Also: `combat.lean.enabled` is on since 2026-12-24.
