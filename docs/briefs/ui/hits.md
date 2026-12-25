# Hits one can feel (lane combat, `claude/ui-hits`, `UI-PASS.md` on `claude/orders`)
The owner, after the cave fight: "it also lacks feedback: we don't have a lot of info to know when we actually hit (FX, sound?)", and "felt very hard without changing my stats".

## State (2026-12-25) and next step
- Points 1, 2 and 3 are built; the hits are in `claude/ui` since 9dcbe184e. Point 3 is `first-fights.md`: Normal is milder. Its aim is only
  half met (two foes at once still win, and care does not pay more than swinging): that needs a rule, so a word from the owner.
- **Dust on a wall: repaired** (fourth round in the real game). It was too faint and too small, and it stayed behind the striker's back: on a
  middle-grey wall nothing of it could be told apart 0.2 s after the blow, and none of it ever came 0.35 m aside. The puffs of a plain and of a
  stone wall are bigger, denser and go aside along the wall. Not seen in the game; look first whether they are now too much (files
  `bevyrrowind/base/records/fx/hit_dust.ron`, `hit_stone.ron`; a dev build takes a saved file at the next blow). Measure any burst:
  `FX_FILE=<whole path> cargo test -p sf_fx_bevy --lib how_much_a_burst_shows -- --ignored --nocapture` (10 s, a software renderer will do).
- **"Slower enemy attacks" in Options works now** (it did nothing), and Story's foes wind up at 0.85: `first-fights.md`.
- **Next step:** none open for version 1 in this part but what a look in the game or CI finds. After 16:00: `AFTER-V1.md`, `claude/after-arrows` (merge `main`, compile).
- **Costs:** `combat.sound.swing.enabled` is marked as costing nothing (one comparison while a swing runs). `combat.sound.enabled` is not: while a
  swing can hit, it looks for a wall before the blade, as `fx.hits.enabled` does. To measure it alone: `ab combat.sound.enabled true,false` with
  `fx.hits.enabled` off, striking a wall. While nobody swings it only goes over the fighters once a tick.
- **Try it:** `bevyrrowind scene level-sparring` with sound, Insert, or any fight. Strike, strike past, strike into a guard, strike a wall: can you tell the four apart with your eyes shut, and with the sound off?
- Look first at: whether the swish and the fist sounds exist in the real install (a missing one is one warning in the log), whether the bursts are too much, whether a light hit's view kick is now too strong.
- Decided by the agents, owner to confirm: a held guard lights nothing on the bar although a third of the damage gets through; with a lock the bar stays with the locked foe.
- Not solved: a wall's sound comes from whoever swung; a crate that can break is silent while `audio.impact.enabled` is off; no cries of pain or death; the sparring dummy refills as it dies, so its last blow may light nothing.
- CI never ran on this branch; `cargo deny` was not run. `sf_fx_bevy`'s drawing tests pass here on a software renderer (4 passed, 5 ignored).
- CHANGELOG lines: A hit, a guard, a miss and a struck wall each have their own sound. Blows show blood, sparks, splinters or dust (`fx.hits.enabled`, on). Light hits show on the struck body, and swings lean to a lower or higher foe (both on now). The foe's bar lights up what a blow took. On Normal foes strike one at a time and do 0.6 of the damage; Story 0.4.

## What plays when a blow lands, before this branch (read from the code of batch 18, 2026-12-25)
| What | Before | On in the game | Seen or heard by the owner |
|---|---|---|---|
| Sound of a hit | The struck armour's, then the wound's; always at the same pitch, the same for a dagger and an axe | yes | scene run with sound, no verdict on it |
| Sound of a swing, a miss | none | - | - |
| Sound of a guarded blow | The armour's; on bare flesh and creatures none | partly | no |
| A wall struck | none (dust is built) | off | no |
| Stop | 0.05 to 0.10 s, both sides | yes | confirmed (CB-1) |
| Camera shake | light hit about 0.03 degrees: not to be seen | yes | no verdict |
| Pad rumble | small, by weight | yes | not said |
| First person: view kick | 0.7 to 1.2 degrees, the one who strikes only | yes | no verdict of its own |
| Blood, sparks, splinters | built, a record per material | **off** (`fx.enabled`) | never |
| The struck body gives | built | **off** (`combat.flinch.enabled`) | never |
| Reel when the poise breaks, push | built | yes | failed: light hits show nothing (BG-195) |
| Red edge when hurt | on the attacker's side | yes | confirmed |
| Bar over the foe | with a trail of what was taken; it shows on a miss too | yes | passed (CB-18) |
| Cry of pain or death | none | - | - |

## After (`claude/ui-hits`; tested headless, nothing heard or seen yet)
| What | After | On in the game | Switch |
|---|---|---|---|
| Sound of a hit | What was struck (bare skin, light, medium or heavy armour over the wound), then what the weapon adds (a fist's smack, a thud for axes and blunt weapons); pitch and volume differ a little each time | yes | `combat.sound.enabled` |
| Sound of a swing | A swish just before the blade can hit: high for daggers and fists, low for two-handers; yours, the foe's, a creature's | yes | `combat.sound.swing.enabled` |
| A miss | The swish alone | yes | the same |
| Sound of a guarded blow | Metal or wood by the weapon that guards, a dull knock for bare hands; never the wound. Creatures too | yes | `combat.sound.enabled` |
| A wall struck | A knock by its surface (stone, wood, metal, else dull), and dust or chips out of it, once a swing | yes | `combat.sound.enabled`, `fx.hits.enabled` |
| Blood, sparks, splinters | At the point struck, by what was struck; a guard: by the weapon that guards | yes | `fx.hits.enabled` (all particles: `fx.enabled`) |
| The struck body gives | The upper body gives, by the side the blow came from, yours and a foe's; a creature's joints jerk; in first person your view tilts | yes | `combat.flinch.enabled` |
| A lower or higher foe | Body and blade lean toward it | yes | `combat.lean.enabled` |
| Bar over the foe | The part a blow took lights up at once, pale and a little taller than the bar, for 0.6 s, then drains. A miss, a guarded blow or one that took nothing lights nothing. The bar itself still shows whom you swing at | yes | `combat.hud.taken.enabled` |
| Camera shake of a light hit | About 0.05 degrees, a good pixel for a tenth of a second (was 0.02); still less than a medium one. A light hit's view kick (first person, 0.7 to 1.1 degrees) and rumble grow with it | yes | the shake setting in the options; `combat.feel.trauma.small` |

Spells, splashes and used objects also know particles; nobody asked for those, so they stay off (`fx.spells.enabled`, `fx.water.enabled`,
`fx.uses.enabled`; the last on in `level-touch-lab`).

## Requests to lane `menu`
- `theme.css` (morrowind, quiet): a rule with a token of its own for `#sf-enemy-target-taken` and `#sf-enemy-boss-taken` (`background-color`), the
  part of a foe's bar the last blow took. There is no token for it; until then it has the poise strip's pale white (`EnemyBarStyle::taken`).
